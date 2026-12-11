//! Normative model (pure, no storage): Change contract, requirements, scenarios, deltas, tasks and invariants
//! (port of the legacy `normas/modelo.py`).
//!
//! The canonical field order is the one built here; a revision hash is the hash of the contract's canonical TOON.
//! Execution state (progress, approval, evidence) stays out of the contract, so advancing a task does not change the
//! revision. Stored data keeps the legacy Portuguese vocabulary; messages are English.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::{KgError, Result, sources, text, toon};

pub const SCHEMA: i64 = 1;
pub const OPERATIONS: &[&str] = &["adicionar", "modificar", "remover", "renomear"];
pub const LEVELS: &[&str] = &["simples", "medio", "alto", "complexo"];
pub const REQUIREMENT_FIELDS: &[&str] = &["enunciado", "cenarios", "nos", "fontes", "depende"];
pub const CONTRACT_FIELDS: &[&str] = &[
    "esquema",
    "id",
    "titulo",
    "motivacao",
    "objetivo",
    "escopo",
    "naoObjetivos",
    "design",
    "dependencias",
    "decisoes",
    "deltas",
    "tarefas",
    "origem",
];
const REQUIRED: &[&str] = &[
    "id",
    "titulo",
    "objetivo",
    "escopo",
    "naoObjetivos",
    "design",
    "decisoes",
    "deltas",
    "tarefas",
];
const DELTA_FIELDS: &[&str] = &[
    "id",
    "capacidade",
    "operacao",
    "requisito",
    "nome",
    "novoNome",
    "motivo",
    "base",
    "conteudo",
    "cenariosRemovidos",
];
const TASK_FIELDS: &[&str] = &[
    "id",
    "titulo",
    "descricao",
    "obrigatoria",
    "depende",
    "cenarios",
    "escopo",
    "criterios",
];
pub const TEXT_MAX: usize = 20_000;
pub const ITEMS_MAX: usize = 500;

struct Patterns {
    change_id: Regex,
    item_id: Regex,
    node_id: Regex,
    normative: Regex,
    trigger: Regex,
    outcome: Regex,
    phase_id: Regex,
}

fn re() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        change_id: Regex::new(r"^[a-z0-9]+(?:-[a-z0-9]+)*$").unwrap(),
        item_id: Regex::new(r"^[A-Za-z0-9]+(?:[-._][A-Za-z0-9]+)*$").unwrap(),
        node_id: Regex::new(r"^[a-z0-9-]+:[a-z0-9]+(?:-[a-z0-9]+)*$").unwrap(),
        normative: Regex::new(r"\b(SHALL|MUST|DEVE|DEVEM)\b").unwrap(),
        trigger: Regex::new(r"(?i)^\W*(WHEN|QUANDO)\b").unwrap(),
        outcome: Regex::new(r"(?i)^\W*(THEN|ENTÃO|ENTAO)\b").unwrap(),
        phase_id: Regex::new(r"^F[0-9A-Za-z.-]{1,20}$").unwrap(),
    })
}

pub fn is_change_id(s: &str) -> bool {
    re().change_id.is_match(s)
}

pub fn has_normative_word(s: &str) -> bool {
    re().normative.is_match(s)
}

pub fn err(code: &str, message: impl Into<String>, path: &str, hint: &str) -> KgError {
    let mut e = KgError::new(code, message).at(path);
    if !hint.is_empty() {
        e = e.hint(hint);
    }
    e
}

pub fn sha(text: &str) -> String {
    format!("sha256:{:x}", Sha256::digest(text.as_bytes()))
}

// ------------------------------------------------------------------ small Value helpers

pub fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

pub fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

pub fn strs(v: &Value, k: &str) -> Vec<String> {
    arr(v, k)
        .iter()
        .filter_map(Value::as_str)
        .map(String::from)
        .collect()
}

/// Python truthiness of a JSON value.
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

fn dedup(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|x| seen.insert(x.clone()))
        .collect()
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn repr(v: &Value) -> String {
    match v {
        Value::String(s) => format!("{s:?}"),
        Value::Null => "None".into(),
        other => other.to_string(),
    }
}

// ------------------------------------------------------------------ problems with localized diagnostics

/// Problems found while normalizing; raised together (the first one leads, all go in `errors`).
#[derive(Default)]
pub struct Problems(pub Vec<Value>);

impl Problems {
    pub fn add(&mut self, path: &str, message: impl Into<String>, hint: &str, code: &str) {
        let mut p = json!({"code": code, "path": path, "message": message.into()});
        if !hint.is_empty() {
            p["hint"] = hint.into();
        }
        self.0.push(p);
    }

    fn bad(&mut self, path: &str, message: impl Into<String>) {
        self.add(path, message, "", "CONTRATO_INVALIDO");
    }

    pub fn raise(&self) -> Result<()> {
        refuse(&self.0)
    }
}

/// Raises the first problem with all of them in `errors` (no-op when empty).
pub fn refuse(problems: &[Value]) -> Result<()> {
    let Some(first) = problems.first() else {
        return Ok(());
    };
    let rest = if problems.len() > 1 {
        format!(" (and {} more; see 'errors')", problems.len() - 1)
    } else {
        String::new()
    };
    Err(err(
        s(first, "code"),
        format!("{}{rest}", s(first, "message")),
        s(first, "path"),
        s(first, "hint"),
    )
    .with_errors(problems.to_vec()))
}

fn text_field(
    p: &mut Problems,
    v: Option<&Value>,
    path: &str,
    required: bool,
    max: usize,
    line: bool,
) -> Option<String> {
    let blank = match v {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        _ => false,
    };
    if blank {
        if required {
            p.add(
                path,
                "required field missing or empty",
                "Fill in the text",
                "CONTRATO_INVALIDO",
            );
        }
        return None;
    }
    let Some(raw) = v.and_then(Value::as_str) else {
        p.bad(path, "expected text");
        return None;
    };
    let t = raw.replace("\r\n", "\n").trim().to_string();
    if chars(&t) > max {
        p.add(
            path,
            format!("text with {} characters; maximum {max}", chars(&t)),
            "Summarize or split it",
            "CONTRATO_INVALIDO",
        );
    }
    if line && t.contains('\n') {
        p.bad(path, "expected a single line");
    }
    Some(t)
}

fn text(p: &mut Problems, v: Option<&Value>, path: &str) -> Option<String> {
    text_field(p, v, path, true, TEXT_MAX, false)
}

fn list<'a>(
    p: &mut Problems,
    v: Option<&'a Value>,
    path: &str,
    required: bool,
    min: usize,
) -> Vec<&'a Value> {
    match v {
        None | Some(Value::Null) => {
            if required {
                p.add(
                    path,
                    "required field missing",
                    "Use a list (it may be empty when allowed)",
                    "CONTRATO_INVALIDO",
                );
            }
            vec![]
        }
        Some(Value::Array(a)) => {
            if a.len() < min {
                p.bad(path, format!("the list needs at least {min} item(s)"));
            }
            if a.len() > ITEMS_MAX {
                p.bad(
                    path,
                    format!("list with {} items; maximum {ITEMS_MAX}", a.len()),
                );
                return vec![];
            }
            a.iter().collect()
        }
        Some(_) => {
            p.bad(path, "expected a list");
            vec![]
        }
    }
}

fn texts(
    p: &mut Problems,
    v: Option<&Value>,
    path: &str,
    required: bool,
    min: usize,
    max: usize,
) -> Vec<String> {
    list(p, v, path, required, min)
        .into_iter()
        .enumerate()
        .filter_map(|(i, x)| text_field(p, Some(x), &format!("{path}[{i}]"), true, max, false))
        .collect()
}

fn object(p: &mut Problems, v: Option<&Value>, path: &str, accepted: &[&str]) -> Value {
    let Some(Value::Object(o)) = v else {
        p.bad(path, "expected an object");
        return json!({});
    };
    for k in o.keys() {
        if !accepted.contains(&k.as_str()) {
            let at = if path.is_empty() {
                k.clone()
            } else {
                format!("{path}.{k}")
            };
            p.add(
                &at,
                format!("unknown field: {k}"),
                &format!("Accepted fields: {}", accepted.join(", ")),
                "CONTRATO_INVALIDO",
            );
        }
    }
    Value::Object(o.clone())
}

fn ident(p: &mut Problems, v: Option<&Value>, path: &str, pattern: &Regex) -> Value {
    match v.and_then(Value::as_str) {
        Some(x) if pattern.is_match(x) && chars(x) <= 80 => Value::String(x.into()),
        _ => {
            p.add(
                path,
                format!("invalid id: {}", v.map(repr).unwrap_or("None".into())),
                "Use letters, digits, '-', '.' or '_' (up to 80)",
                "CONTRATO_INVALIDO",
            );
            Value::Null
        }
    }
}

fn unique(p: &mut Problems, items: &[Value], path: &str, key: &str) {
    let mut seen = Vec::<Value>::new();
    for (i, x) in items.iter().enumerate() {
        let v = x.get(key).cloned().unwrap_or(Value::Null);
        if seen.contains(&v) {
            let shown = v.as_str().map(String::from).unwrap_or_else(|| repr(&v));
            p.add(
                &format!("{path}[{i}]"),
                format!("duplicate {key}: {shown}"),
                "",
                "ID_DUPLICADO",
            );
        }
        seen.push(v);
    }
}

/// A cycle (list of ids) in the dependency graph `{id: [ids]}` (insertion order), or None.
pub fn cycle_in(graph: &[(String, Vec<String>)]) -> Option<Vec<String>> {
    let index: HashMap<&str, usize> = graph
        .iter()
        .enumerate()
        .map(|(i, (k, _))| (k.as_str(), i))
        .collect();
    let mut state = vec![0u8; graph.len()];
    let mut stack: Vec<usize> = Vec::new();
    fn visit(
        n: usize,
        graph: &[(String, Vec<String>)],
        index: &HashMap<&str, usize>,
        state: &mut [u8],
        stack: &mut Vec<usize>,
    ) -> Option<Vec<String>> {
        state[n] = 1;
        stack.push(n);
        for m in &graph[n].1 {
            let Some(&j) = index.get(m.as_str()) else {
                continue;
            };
            if state[j] == 1 {
                let at = stack.iter().position(|&x| x == j).unwrap();
                let mut c: Vec<String> = stack[at..].iter().map(|&x| graph[x].0.clone()).collect();
                c.push(graph[j].0.clone());
                return Some(c);
            }
            if state[j] == 0
                && let Some(c) = visit(j, graph, index, state, stack)
            {
                return Some(c);
            }
        }
        state[n] = 2;
        stack.pop();
        None
    }
    for n in 0..graph.len() {
        if state[n] == 0
            && let Some(c) = visit(n, graph, &index, &mut state, &mut stack)
        {
            return Some(c);
        }
    }
    None
}

// ------------------------------------------------------------------ phase, capability, references

/// Planning phase `{id, nome?}`; None removes. Operational metadata: it lives in the state, outside the hash.
pub fn normalize_phase(raw: &Value, path: &str) -> Result<Option<Value>> {
    let raw = match raw {
        Value::Null => return Ok(None),
        Value::String(s) => json!({"id": s}),
        other => other.clone(),
    };
    let bad = |m: String, at: String, hint: &str| err("FASE_INVALIDA", m, &at, hint);
    let Some(o) = raw
        .as_object()
        .filter(|o| o.keys().all(|k| k == "id" || k == "nome"))
    else {
        return Err(bad(
            "a phase is {id, nome?}".into(),
            path.into(),
            "E.g. {\"id\": \"F2\", \"nome\": \"Operations\"}",
        ));
    };
    let id = o
        .get("id")
        .and_then(Value::as_str)
        .filter(|i| re().phase_id.is_match(i));
    let Some(id) = id else {
        return Err(bad(
            format!(
                "invalid phase id: {}",
                o.get("id").map(repr).unwrap_or("None".into())
            ),
            format!("{path}.id"),
            "Use F followed by 1 to 20 letters, digits, '.' or '-' (e.g. F2, F001, F2.1)",
        ));
    };
    let mut out = json!({"id": id});
    if let Some(name) = o.get("nome").filter(|n| !n.is_null()) {
        match name.as_str() {
            Some(n) if !n.trim().is_empty() && !n.contains('\n') && chars(n) <= 120 => {
                out["nome"] = n.trim().into()
            }
            _ => {
                return Err(bad(
                    "invalid phase name".into(),
                    format!("{path}.nome"),
                    "One line, up to 120 characters",
                ));
            }
        }
    }
    Ok(Some(out))
}

pub fn check_capability(cap: &Value, path: &str) -> Result<String> {
    let parts: Vec<&str> = cap
        .as_str()
        .map(|c| c.split('/').collect())
        .unwrap_or_default();
    if parts.is_empty()
        || parts.len() > 6
        || parts.iter().any(|p| !is_change_id(p) || chars(p) > 80)
    {
        return Err(err(
            "CAPACIDADE_INVALIDA",
            format!("invalid capability: {}", repr(cap)),
            path,
            "Use kebab-case segments separated by '/', up to 6 levels (e.g. graph/model)",
        ));
    }
    Ok(cap.as_str().unwrap().to_string())
}

pub fn requirement_ref(cap: &str, req: &str) -> String {
    format!("{cap}#{req}")
}

pub fn scenario_ref(cap: &str, req: &str, scenario: &str) -> String {
    format!("{cap}#{req}#{scenario}")
}

fn slug80(name: &str) -> String {
    let s: String = text::slugify(name).chars().take(80).collect();
    s.trim_matches('-').to_string()
}

// ------------------------------------------------------------------ scenarios and requirement content

fn scenarios(p: &mut Problems, v: Option<&Value>, path: &str, strict: bool) -> Vec<Value> {
    let mut out = Vec::new();
    for (i, c) in list(p, v, path, false, 0).into_iter().enumerate() {
        let at = format!("{path}[{i}]");
        let c = object(p, Some(c), &at, &["id", "nome", "obrigatorio", "passos"]);
        let name = text_field(p, c.get("nome"), &format!("{at}.nome"), true, 300, true);
        let id = match c.get("id").filter(|x| truthy(Some(x))) {
            Some(x) => Some(x.clone()),
            None => name.as_deref().map(|n| Value::String(slug80(n))),
        };
        let id = ident(p, id.as_ref(), &format!("{at}.id"), &re().item_id);
        let steps = texts(p, c.get("passos"), &format!("{at}.passos"), true, 1, 2000);
        if strict
            && !steps.is_empty()
            && !(steps.iter().any(|x| re().trigger.is_match(x))
                && steps.iter().any(|x| re().outcome.is_match(x)))
        {
            p.add(
                &format!("{at}.passos"),
                "the scenario needs a WHEN/QUANDO step and a THEN/ENTÃO step",
                "",
                "CENARIO_INVALIDO",
            );
        }
        let required = c.get("obrigatorio").cloned().unwrap_or(Value::Bool(true));
        if !required.is_boolean() {
            p.bad(&format!("{at}.obrigatorio"), "expected true or false");
        }
        out.push(json!({"id": id, "nome": name, "obrigatorio": truthy(Some(&required)), "passos": steps}));
    }
    unique(p, &out, path, "id");
    out
}

fn content(p: &mut Problems, v: Option<&Value>, path: &str, strict: bool) -> Value {
    let v = object(p, v, path, REQUIREMENT_FIELDS);
    let statement = text(p, v.get("enunciado"), &format!("{path}.enunciado"));
    if strict && statement.as_deref().is_some_and(|s| !has_normative_word(s)) {
        p.add(
            &format!("{path}.enunciado"),
            "statement without a normative word (SHALL, MUST, DEVE or DEVEM)",
            "Write what the product MUST do",
            "ENUNCIADO_NAO_NORMATIVO",
        );
    }
    let scen = scenarios(p, v.get("cenarios"), &format!("{path}.cenarios"), strict);
    if strict && scen.is_empty() {
        p.add(
            &format!("{path}.cenarios"),
            "the requirement needs at least one acceptance scenario",
            "",
            "CENARIO_AUSENTE",
        );
    }
    let nodes = texts(p, v.get("nos"), &format!("{path}.nos"), false, 0, 2000);
    for (i, n) in nodes.iter().enumerate() {
        if !re().node_id.is_match(n) {
            p.add(
                &format!("{path}.nos[{i}]"),
                format!("invalid node id: {n:?}"),
                "Use <type>:<slug>",
                "REFERENCIA_INVALIDA",
            );
        }
    }
    let srcs = texts(
        p,
        v.get("fontes"),
        &format!("{path}.fontes"),
        false,
        0,
        2000,
    );
    for (i, f) in srcs.iter().enumerate() {
        if let Err(e) = sources::parse_short(f) {
            p.add(
                &format!("{path}.fontes[{i}]"),
                e.message,
                "",
                "REFERENCIA_INVALIDA",
            );
        }
    }
    let deps = texts(
        p,
        v.get("depende"),
        &format!("{path}.depende"),
        false,
        0,
        2000,
    );
    for (i, d) in deps.iter().enumerate() {
        if d.matches('#').count() != 1 {
            p.add(
                &format!("{path}.depende[{i}]"),
                format!("invalid requirement reference: {d:?}"),
                "Use <capability>#<requirement>",
                "REFERENCIA_INVALIDA",
            );
        }
    }
    json!({"enunciado": statement, "cenarios": scen, "nos": dedup(nodes), "fontes": dedup(srcs), "depende": dedup(deps)})
}

/// Hash of a requirement: TOON of its name and content fields (missing ones as empty).
pub fn requirement_hash(name: &str, content: &Value) -> String {
    let mut m = Map::new();
    m.insert("nome".into(), name.into());
    for k in REQUIREMENT_FIELDS {
        let v = content.get(*k).filter(|x| truthy(Some(x))).cloned();
        m.insert(
            (*k).into(),
            v.unwrap_or_else(|| {
                if *k == "enunciado" {
                    json!("")
                } else {
                    json!([])
                }
            }),
        );
    }
    sha(&toon::encode(&Value::Object(m)).unwrap_or_default())
}

// ------------------------------------------------------------------ Change contract

fn delta(p: &mut Problems, d: &Value, i: usize, strict: bool) -> Value {
    let at = format!("deltas[{i}]");
    let d = object(p, Some(d), &at, DELTA_FIELDS);
    let op = d
        .get("operacao")
        .and_then(Value::as_str)
        .filter(|o| OPERATIONS.contains(o))
        .map(String::from);
    if op.is_none() {
        p.add(
            &format!("{at}.operacao"),
            format!(
                "invalid operation: {}",
                d.get("operacao").map(repr).unwrap_or("None".into())
            ),
            &format!("Use: {}", OPERATIONS.join(", ")),
            "CONTRATO_INVALIDO",
        );
    }
    let op_s = op.as_deref().unwrap_or("");
    let cap = match check_capability(
        d.get("capacidade").unwrap_or(&Value::Null),
        &format!("{at}.capacidade"),
    ) {
        Ok(c) => Value::String(c),
        Err(e) => {
            p.add(
                e.path.as_deref().unwrap_or(""),
                e.message,
                e.hint.as_deref().unwrap_or(""),
                &e.code,
            );
            d.get("capacidade").cloned().unwrap_or(Value::Null)
        }
    };
    let name = text_field(
        p,
        d.get("nome"),
        &format!("{at}.nome"),
        op_s == "adicionar",
        300,
        true,
    );
    let req = match d.get("requisito").filter(|x| truthy(Some(x))) {
        Some(r) => Some(r.clone()),
        None if op_s == "adicionar" => name.as_deref().map(|n| Value::String(slug80(n))),
        None => None,
    };
    let req = ident(p, req.as_ref(), &format!("{at}.requisito"), &re().item_id);
    let id_raw = d
        .get("id")
        .filter(|x| truthy(Some(x)))
        .cloned()
        .unwrap_or_else(|| Value::String(format!("d{}", i + 1)));
    let id = ident(p, Some(&id_raw), &format!("{at}.id"), &re().item_id);
    let mut out = json!({"id": id, "capacidade": cap, "operacao": op.clone().map(Value::String).unwrap_or(d.get("operacao").cloned().unwrap_or(Value::Null)), "requisito": req});
    if op_s == "adicionar" {
        out["nome"] = name.into();
    }
    if op_s == "renomear" {
        out["novoNome"] = text_field(
            p,
            d.get("novoNome"),
            &format!("{at}.novoNome"),
            true,
            300,
            true,
        )
        .into();
    }
    if op_s == "remover" || truthy(d.get("motivo")) {
        out["motivo"] = text(p, d.get("motivo"), &format!("{at}.motivo")).into();
    }
    if let Some(base) = d.get("base").filter(|b| !b.is_null())
        && op_s != "adicionar"
    {
        let b = object(p, Some(base), &format!("{at}.base"), &["revisao", "hash"]);
        let rev_ok = b.get("revisao").is_some_and(|r| r.is_i64() || r.is_u64());
        if !rev_ok || !b.get("hash").is_some_and(Value::is_string) {
            p.bad(
                &format!("{at}.base"),
                "invalid base: it needs revisao (integer) and hash",
            );
        }
        out["base"] = json!({"revisao": b.get("revisao").cloned().unwrap_or(Value::Null), "hash": b.get("hash").cloned().unwrap_or(Value::Null)});
    }
    if op_s == "adicionar" || op_s == "modificar" {
        match d.get("conteudo").filter(|c| !c.is_null()) {
            None => p.bad(
                &format!("{at}.conteudo"),
                "required field missing: the full requirement (statement and scenarios)",
            ),
            Some(c) => out["conteudo"] = content(p, Some(c), &format!("{at}.conteudo"), strict),
        }
    } else if d.get("conteudo").is_some_and(|c| !c.is_null()) {
        p.add(
            &format!("{at}.conteudo"),
            format!("'{op_s}' does not take content"),
            "Use a 'modificar' delta to change the requirement",
            "CONTRATO_INVALIDO",
        );
    }
    if truthy(d.get("cenariosRemovidos")) {
        out["cenariosRemovidos"] = texts(
            p,
            d.get("cenariosRemovidos"),
            &format!("{at}.cenariosRemovidos"),
            false,
            0,
            2000,
        )
        .into();
    }
    out
}

fn task(p: &mut Problems, t: &Value, i: usize) -> Value {
    let at = format!("tarefas[{i}]");
    let t = object(p, Some(t), &at, TASK_FIELDS);
    let required = t.get("obrigatoria").cloned().unwrap_or(Value::Bool(true));
    if !required.is_boolean() {
        p.bad(&format!("{at}.obrigatoria"), "expected true or false");
    }
    let id = ident(p, t.get("id"), &format!("{at}.id"), &re().item_id);
    let title = text_field(
        p,
        t.get("titulo"),
        &format!("{at}.titulo"),
        true,
        1000,
        false,
    );
    let deps = texts(
        p,
        t.get("depende"),
        &format!("{at}.depende"),
        false,
        0,
        2000,
    );
    let scen = texts(
        p,
        t.get("cenarios"),
        &format!("{at}.cenarios"),
        false,
        0,
        2000,
    );
    let scope = texts(p, t.get("escopo"), &format!("{at}.escopo"), false, 0, 400);
    let criteria = texts(
        p,
        t.get("criterios"),
        &format!("{at}.criterios"),
        false,
        0,
        2000,
    );
    for (j, e) in scope.iter().enumerate() {
        if e.starts_with('/') || e.split('/').any(|x| x == "..") {
            p.add(
                &format!("{at}.escopo[{j}]"),
                format!("scope outside the workspace: {e}"),
                "Use relative paths",
                "CAMINHO_INVALIDO",
            );
        }
    }
    let mut out = json!({"id": id, "titulo": title, "obrigatoria": truthy(Some(&required)), "depende": deps, "cenarios": scen, "escopo": scope, "criterios": criteria});
    if truthy(t.get("descricao")) {
        out["descricao"] = text(p, t.get("descricao"), &format!("{at}.descricao")).into();
    }
    out
}

/// The contract in canonical form, or an error with every invalid path. `strict = false` (import) accepts requirements
/// without a normative word or scenario, which the importer reports as gaps.
pub fn normalize_contract(raw: &Value, strict: bool) -> Result<Value> {
    let mut p = Problems::default();
    let Some(o) = raw.as_object() else {
        return Err(err(
            "CONTRATO_INVALIDO",
            "the Change contract must be an object",
            "",
            "Send change.toon or JSON",
        ));
    };
    object(&mut p, Some(raw), "", CONTRACT_FIELDS);
    for f in REQUIRED {
        if !o.contains_key(*f) {
            p.bad(f, format!("required field missing: {f}"));
        }
    }
    p.raise()?;
    let schema = o.get("esquema").cloned().unwrap_or(json!(SCHEMA));
    if schema != json!(SCHEMA) {
        p.add(
            "esquema",
            format!("schema {} not supported", repr(&schema)),
            &format!("Use {SCHEMA}"),
            "CONTRATO_INVALIDO",
        );
    }
    let id = ident(&mut p, o.get("id"), "id", &re().change_id);
    let mut c = Map::new();
    c.insert("esquema".into(), json!(SCHEMA));
    c.insert("id".into(), id.clone());
    c.insert(
        "titulo".into(),
        text_field(&mut p, o.get("titulo"), "titulo", true, 200, true).into(),
    );
    if truthy(o.get("motivacao")) {
        c.insert(
            "motivacao".into(),
            text(&mut p, o.get("motivacao"), "motivacao").into(),
        );
    }
    c.insert(
        "objetivo".into(),
        text(&mut p, o.get("objetivo"), "objetivo").into(),
    );
    c.insert(
        "escopo".into(),
        texts(&mut p, o.get("escopo"), "escopo", true, 1, 2000).into(),
    );
    c.insert(
        "naoObjetivos".into(),
        texts(&mut p, o.get("naoObjetivos"), "naoObjetivos", true, 0, 2000).into(),
    );
    c.insert(
        "design".into(),
        text_field(&mut p, o.get("design"), "design", false, 100_000, false)
            .unwrap_or_default()
            .into(),
    );
    let deps = texts(
        &mut p,
        o.get("dependencias"),
        "dependencias",
        false,
        0,
        2000,
    );
    for (i, d) in deps.iter().enumerate() {
        if !is_change_id(d) || Some(d.as_str()) == id.as_str() {
            p.add(
                &format!("dependencias[{i}]"),
                format!("invalid dependency: {d:?}"),
                "Cite the id of another Change",
                "REFERENCIA_INVALIDA",
            );
        }
    }
    c.insert("dependencias".into(), dedup(deps).into());
    let mut decisions = Vec::new();
    for (i, d) in list(&mut p, o.get("decisoes"), "decisoes", true, 0)
        .into_iter()
        .enumerate()
    {
        let d = object(
            &mut p,
            Some(d),
            &format!("decisoes[{i}]"),
            &["id", "titulo", "texto"],
        );
        let raw_id = d
            .get("id")
            .filter(|x| truthy(Some(x)))
            .cloned()
            .unwrap_or_else(|| Value::String(format!("dec{}", i + 1)));
        let did = ident(
            &mut p,
            Some(&raw_id),
            &format!("decisoes[{i}].id"),
            &re().item_id,
        );
        let title = text_field(
            &mut p,
            d.get("titulo"),
            &format!("decisoes[{i}].titulo"),
            true,
            300,
            true,
        );
        let body = text(&mut p, d.get("texto"), &format!("decisoes[{i}].texto"));
        decisions.push(json!({"id": did, "titulo": title, "texto": body}));
    }
    unique(&mut p, &decisions, "decisoes", "id");
    c.insert("decisoes".into(), decisions.into());
    let deltas: Vec<Value> = list(&mut p, o.get("deltas"), "deltas", true, 0)
        .into_iter()
        .enumerate()
        .map(|(i, d)| delta(&mut p, d, i, strict))
        .collect();
    unique(&mut p, &deltas, "deltas", "id");
    let mut seen: Vec<((Value, Value), Vec<String>)> = Vec::new();
    for (i, d) in deltas.iter().enumerate() {
        let k = (d["capacidade"].clone(), d["requisito"].clone());
        let op = s(d, "operacao").to_string();
        let pos = seen.iter().position(|(x, _)| *x == k);
        let ops = match pos {
            Some(j) => &mut seen[j].1,
            None => {
                seen.push((k.clone(), vec![]));
                &mut seen.last_mut().unwrap().1
            }
        };
        if !ops.is_empty() {
            let mut all = ops.clone();
            all.push(op.clone());
            all.sort();
            if all != ["modificar", "renomear"] {
                p.add(
                    &format!("deltas[{i}]"),
                    format!(
                        "more than one delta for {}#{}",
                        k.0.as_str().unwrap_or(""),
                        k.1.as_str().unwrap_or("")
                    ),
                    "Only 'renomear' and 'modificar' can coexist on the same requirement",
                    "DELTA_REPETIDO",
                );
            }
        }
        ops.push(op);
    }
    c.insert("deltas".into(), deltas.into());
    let tasks: Vec<Value> = list(&mut p, o.get("tarefas"), "tarefas", true, 0)
        .into_iter()
        .enumerate()
        .map(|(i, t)| task(&mut p, t, i))
        .collect();
    unique(&mut p, &tasks, "tarefas", "id");
    let ids: HashSet<&str> = tasks.iter().filter_map(|t| t["id"].as_str()).collect();
    for (i, t) in tasks.iter().enumerate() {
        for (j, d) in strs(t, "depende").iter().enumerate() {
            if !ids.contains(d.as_str()) {
                p.add(
                    &format!("tarefas[{i}].depende[{j}]"),
                    format!("unknown task: {d}"),
                    "",
                    "REFERENCIA_INVALIDA",
                );
            }
        }
    }
    let graph: Vec<(String, Vec<String>)> = tasks
        .iter()
        .map(|t| {
            (
                t["id"].as_str().unwrap_or("None").to_string(),
                strs(t, "depende"),
            )
        })
        .collect();
    if let Some(cycle) = cycle_in(&graph) {
        p.add(
            "tarefas",
            format!("dependencies in a cycle: {}", cycle.join(" → ")),
            "",
            "DEPENDENCIA_CICLICA",
        );
    }
    c.insert("tarefas".into(), tasks.into());
    if let Some(origin) = o.get("origem").filter(|x| !x.is_null()) {
        c.insert("origem".into(), origin.clone());
    }
    p.raise()?;
    Ok(Value::Object(c))
}

pub fn serialize_contract(contract: &Value) -> Result<String> {
    toon::encode(contract)
}

pub fn contract_hash(contract: &Value) -> Result<String> {
    Ok(sha(&serialize_contract(contract)?))
}

// ------------------------------------------------------------------ current specs and deltas

pub fn empty_spec(cap: &str) -> Value {
    json!({"esquema": SCHEMA, "capacidade": cap, "proposito": "", "revisao": 0, "requisitos": [], "removidos": [], "historico": []})
}

pub fn requirement_of<'a>(spec: Option<&'a Value>, req: &str) -> Option<&'a Value> {
    spec.and_then(|s| arr(s, "requisitos").iter().find(|r| s_eq(r, "id", req)))
}

fn s_eq(v: &Value, k: &str, x: &str) -> bool {
    v.get(k).and_then(Value::as_str) == Some(x)
}

/// Specs keyed by capability, in insertion order.
pub type Specs = Map<String, Value>;

/// Fills the base of new deltas with the current version; a delta that already existed keeps its base (revising a
/// Change is not a rebase: a baseline that moved stays reported as divergent).
pub fn fill_bases(contract: &mut Value, specs: &Specs, previous: Option<&Value>) {
    let old: Vec<((String, String, String), Value)> = previous
        .map(|p| {
            arr(p, "deltas")
                .iter()
                .map(|d| {
                    (
                        (
                            s(d, "capacidade").into(),
                            s(d, "requisito").into(),
                            s(d, "operacao").into(),
                        ),
                        d.get("base").cloned().unwrap_or(Value::Null),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let Some(deltas) = contract.get_mut("deltas").and_then(Value::as_array_mut) else {
        return;
    };
    for d in deltas {
        if s(d, "operacao") == "adicionar" || truthy(d.get("base")) {
            continue;
        }
        let k = (
            s(d, "capacidade").to_string(),
            s(d, "requisito").to_string(),
            s(d, "operacao").to_string(),
        );
        if let Some((_, b)) = old.iter().find(|(x, b)| *x == k && truthy(Some(b))) {
            d["base"] = b.clone();
            continue;
        }
        if let Some(r) = requirement_of(specs.get(&k.0), &k.1) {
            d["base"] = json!({"revisao": r["revisao"], "hash": r["hash"]});
        }
    }
}

/// Application order: rename, modify, remove, add (identity does not change on rename).
pub fn ordered_deltas(deltas: &[Value]) -> Vec<(usize, &Value)> {
    let rank = |op: &str| match op {
        "renomear" => 0,
        "modificar" => 1,
        "remover" => 2,
        "adicionar" => 3,
        _ => 9,
    };
    let mut v: Vec<(usize, &Value)> = deltas.iter().enumerate().collect();
    v.sort_by_key(|(i, d)| (rank(s(d, "operacao")), *i));
    v
}

fn name_key(name: &str) -> String {
    text::key(name)
}

fn touch(current: &mut Value, change_id: &str, now: &str, original: &Value) {
    let name = s(current, "nome").to_string();
    current["hash"] = requirement_hash(&name, current).into();
    if current["hash"] != original["hash"] {
        current["revisao"] = json!(original["revisao"].as_i64().unwrap_or(0) + 1);
    }
    current["atualizadoPorChange"] = change_id.into();
    current["atualizadoEm"] = now.into();
}

/// Applies the deltas over copies of the specs: `(resulting specs of the touched capabilities, problems)`.
/// `specs` holds every current capability (requirement dependencies may cross capabilities).
pub fn simulate(specs: &Specs, contract: &Value, now: &str, by: &str) -> (Specs, Vec<Value>) {
    let mut p = Problems::default();
    let mut new = specs.clone();
    let mut touched: Vec<(String, Vec<Value>)> = Vec::new();
    let cid = s(contract, "id").to_string();
    for (i, d) in ordered_deltas(arr(contract, "deltas")) {
        let at = format!("deltas[{i}]");
        let (cap, req, op) = (
            s(d, "capacidade").to_string(),
            s(d, "requisito").to_string(),
            s(d, "operacao"),
        );
        let mut spec = new.get(&cap).cloned().unwrap_or_else(|| empty_spec(&cap));
        let original = requirement_of(specs.get(&cap), &req).cloned();
        let current_idx = arr(&spec, "requisitos")
            .iter()
            .position(|r| s_eq(r, "id", &req));
        if op != "adicionar" {
            let (Some(_), Some(orig)) = (current_idx, &original) else {
                p.add(
                    &format!("{at}.requisito"),
                    format!("requirement not in the baseline: {cap}#{req}"),
                    "Check the current spec (kg_spec_get) or use 'adicionar'",
                    "REQUISITO_INEXISTENTE",
                );
                continue;
            };
            let base = d.get("base").cloned().unwrap_or(json!({}));
            if base.get("hash") != orig.get("hash") || base.get("revisao") != orig.get("revisao") {
                p.add(
                    &format!("{at}.base"),
                    format!(
                        "divergent baseline in {cap}#{req}: the Change starts from revision {} and the current one is {}",
                        base.get("revisao").map(repr).unwrap_or("None".into()),
                        orig["revisao"]
                    ),
                    "Rebase explicitly (kg_change_rebase)",
                    "BASELINE_DIVERGENTE",
                );
                continue;
            }
        }
        let mut operation = json!({"operacao": op, "requisito": req});
        match op {
            "adicionar" => {
                let name = s(d, "nome").to_string();
                let removed = arr(&spec, "removidos").iter().any(|r| s_eq(r, "id", &req));
                if current_idx.is_some() || removed {
                    p.add(
                        &format!("{at}.requisito"),
                        format!("identity already used in {cap}: {req}"),
                        "Pick another id: identities are not reused",
                        "ID_DUPLICADO",
                    );
                    continue;
                }
                if arr(&spec, "requisitos")
                    .iter()
                    .any(|r| name_key(s(r, "nome")) == name_key(&name))
                {
                    p.add(
                        &format!("{at}.nome"),
                        format!("a requirement named {name:?} already exists in {cap}"),
                        "",
                        "NOME_DUPLICADO",
                    );
                    continue;
                }
                let content = d.get("conteudo").cloned().unwrap_or(json!({}));
                let mut m = Map::new();
                m.insert("id".into(), req.clone().into());
                m.insert("nome".into(), name.clone().into());
                m.insert("revisao".into(), json!(1));
                m.insert("hash".into(), requirement_hash(&name, &content).into());
                if let Some(c) = content.as_object() {
                    for (k, v) in c {
                        m.insert(k.clone(), v.clone());
                    }
                }
                m.insert("atualizadoPorChange".into(), cid.clone().into());
                m.insert("atualizadoEm".into(), now.into());
                operation["hashNovo"] = m["hash"].clone();
                spec["requisitos"]
                    .as_array_mut()
                    .unwrap()
                    .push(Value::Object(m));
            }
            "renomear" => {
                let idx = current_idx.unwrap();
                let reqs = spec["requisitos"].as_array_mut().unwrap();
                let new_name = s(d, "novoNome").to_string();
                if reqs
                    .iter()
                    .enumerate()
                    .any(|(j, r)| j != idx && name_key(s(r, "nome")) == name_key(&new_name))
                {
                    p.add(
                        &format!("{at}.novoNome"),
                        format!("a requirement named {new_name:?} already exists in {cap}"),
                        "",
                        "NOME_DUPLICADO",
                    );
                    continue;
                }
                let current = &mut reqs[idx];
                operation["nomeAnterior"] = current["nome"].clone();
                operation["nomeNovo"] = new_name.clone().into();
                operation["hashAnterior"] = current["hash"].clone();
                current["nome"] = new_name.into();
                touch(current, &cid, now, original.as_ref().unwrap());
                operation["hashNovo"] = current["hash"].clone();
            }
            "modificar" => {
                let idx = current_idx.unwrap();
                let reqs = spec["requisitos"].as_array_mut().unwrap();
                let content = d.get("conteudo").cloned().unwrap_or(json!({}));
                let new_ids: HashSet<&str> = arr(&content, "cenarios")
                    .iter()
                    .map(|c| s(c, "id"))
                    .collect();
                let lost: Vec<String> = arr(&reqs[idx], "cenarios")
                    .iter()
                    .map(|c| s(c, "id").to_string())
                    .filter(|c| !new_ids.contains(c.as_str()))
                    .collect();
                let declared: HashSet<String> = strs(d, "cenariosRemovidos").into_iter().collect();
                let forgotten: Vec<&String> =
                    lost.iter().filter(|c| !declared.contains(*c)).collect();
                if !forgotten.is_empty() {
                    p.add(
                        &format!("{at}.conteudo.cenarios"),
                        format!(
                            "the modification omits current scenarios: {}",
                            forgotten
                                .iter()
                                .map(|s| s.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        "Copy them into the content or declare them in cenariosRemovidos",
                        "CENARIO_OMITIDO",
                    );
                    continue;
                }
                let mut ghosts: Vec<&String> =
                    declared.iter().filter(|c| !lost.contains(c)).collect();
                ghosts.sort();
                if !ghosts.is_empty() {
                    p.add(
                        &format!("{at}.cenariosRemovidos"),
                        format!(
                            "scenarios declared as removed that do not leave: {}",
                            ghosts
                                .iter()
                                .map(|s| s.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        "",
                        "REFERENCIA_INVALIDA",
                    );
                    continue;
                }
                let current = &mut reqs[idx];
                operation["hashAnterior"] = current["hash"].clone();
                if let Some(c) = content.as_object() {
                    for (k, v) in c {
                        current[k.as_str()] = v.clone();
                    }
                }
                touch(current, &cid, now, original.as_ref().unwrap());
                operation["hashNovo"] = current["hash"].clone();
            }
            _ => {
                let idx = current_idx.unwrap();
                let current = spec["requisitos"].as_array_mut().unwrap().remove(idx);
                operation["hashAnterior"] = current["hash"].clone();
                spec["removidos"].as_array_mut().unwrap().push(json!({
                    "id": req, "nome": current["nome"], "revisao": current["revisao"], "hash": current["hash"],
                    "removidoPorChange": cid, "em": now, "motivo": d.get("motivo").cloned().unwrap_or(json!("")),
                    "snapshot": original,
                }));
            }
        }
        new.insert(cap.clone(), spec);
        match touched.iter_mut().find(|(c, _)| *c == cap) {
            Some((_, ops)) => ops.push(operation),
            None => touched.push((cap, vec![operation])),
        }
    }
    // requirement dependencies in the resulting state: no dangling reference and no cycle
    let touched_caps: HashSet<&str> = touched.iter().map(|(c, _)| c.as_str()).collect();
    let mut existing = HashSet::new();
    let mut graph: Vec<(String, Vec<String>)> = Vec::new();
    for (cap, sp) in &new {
        for r in arr(sp, "requisitos") {
            let k = requirement_ref(cap, s(r, "id"));
            existing.insert(k.clone());
            graph.push((k, strs(r, "depende")));
        }
    }
    for (origin, deps) in &graph {
        let cap = origin.split('#').next().unwrap_or("");
        for d in deps {
            if !existing.contains(d)
                && (touched_caps.contains(cap)
                    || touched_caps.contains(d.split('#').next().unwrap_or("")))
            {
                p.add(
                    "deltas",
                    format!("{origin} depends on {d}, which does not exist in the result"),
                    "Remove the dependency in the same Change or keep the requirement",
                    "DEPENDENCIA_REMOVIDA",
                );
            }
        }
    }
    if let Some(cycle) = cycle_in(&graph)
        && cycle
            .iter()
            .any(|x| touched_caps.contains(x.split('#').next().unwrap_or("")))
    {
        p.add(
            "deltas",
            format!("requirement dependencies in a cycle: {}", cycle.join(" → ")),
            "",
            "DEPENDENCIA_CICLICA",
        );
    }
    let mut out = Map::new();
    for (cap, ops) in touched {
        let mut spec = new.get(&cap).cloned().unwrap();
        let rev = spec["revisao"].as_i64().unwrap_or(0) + 1;
        spec["revisao"] = json!(rev);
        if let Some(r) = spec["requisitos"].as_array_mut() {
            r.sort_by(|a, b| s(a, "id").cmp(s(b, "id")));
        }
        spec["historico"]
            .as_array_mut()
            .unwrap()
            .push(json!({"revisao": rev, "change": cid, "em": now, "por": by, "operacoes": ops}));
        out.insert(cap, spec);
    }
    (out, p.0)
}

/// Items the presentation must cover: `{reference: {tipo, obrigatorio}}`, in order.
pub fn normative_items(contract: &Value) -> Vec<(String, &'static str, bool)> {
    let mut items: Vec<(String, &'static str, bool)> = Vec::new();
    let mut put =
        |k: String, t: &'static str, req: bool| match items.iter_mut().find(|(x, _, _)| *x == k) {
            Some(e) => *e = (k, t, req),
            None => items.push((k, t, req)),
        };
    for d in arr(contract, "deltas") {
        put(format!("delta:{}", s(d, "id")), "delta", true);
        put(
            format!(
                "requisito:{}",
                requirement_ref(s(d, "capacidade"), s(d, "requisito"))
            ),
            "requisito",
            true,
        );
        for c in d.get("conteudo").map(|c| arr(c, "cenarios")).unwrap_or(&[]) {
            let r = scenario_ref(s(d, "capacidade"), s(d, "requisito"), s(c, "id"));
            put(
                format!("cenario:{r}"),
                "cenario",
                c.get("obrigatorio")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
            );
        }
    }
    for t in arr(contract, "tarefas") {
        put(format!("tarefa:{}", s(t, "id")), "tarefa", true);
    }
    for d in arr(contract, "decisoes") {
        put(format!("decisao:{}", s(d, "id")), "decisao", true);
    }
    items
}

/// Scenarios conformance must cover: those of added or modified content.
pub fn applicable_scenarios(contract: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for d in arr(contract, "deltas") {
        for c in d.get("conteudo").map(|c| arr(c, "cenarios")).unwrap_or(&[]) {
            out.push(json!({
                "ref": scenario_ref(s(d, "capacidade"), s(d, "requisito"), s(c, "id")),
                "delta": d["id"],
                "requisito": requirement_ref(s(d, "capacidade"), s(d, "requisito")),
                "cenario": c,
            }));
        }
    }
    out
}

/// Semantic differences between two contract revisions, per section and item.
pub fn diff_contracts(from: &Value, to: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let null = Value::Null;
    for f in CONTRACT_FIELDS {
        let a = from.get(*f).unwrap_or(&null);
        let b = to.get(*f).unwrap_or(&null);
        if a == b {
            continue;
        }
        if matches!(*f, "deltas" | "tarefas" | "decisoes") {
            let ia: Vec<(&str, &Value)> = a
                .as_array()
                .map(|x| x.iter().map(|v| (s(v, "id"), v)).collect())
                .unwrap_or_default();
            let ib: Vec<(&str, &Value)> = b
                .as_array()
                .map(|x| x.iter().map(|v| (s(v, "id"), v)).collect())
                .unwrap_or_default();
            let mut keys: Vec<&str> = ia.iter().chain(ib.iter()).map(|(k, _)| *k).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let x = ia.iter().find(|(i, _)| *i == k).map(|(_, v)| *v);
                let y = ib.iter().find(|(i, _)| *i == k).map(|(_, v)| *v);
                if x == y {
                    continue;
                }
                let kind = if x.is_none() {
                    "adicionado"
                } else if y.is_none() {
                    "removido"
                } else {
                    "alterado"
                };
                let mut fields: Vec<String> = x
                    .and_then(Value::as_object)
                    .map(|o| o.keys().cloned().collect())
                    .unwrap_or_default();
                fields.extend(
                    y.and_then(Value::as_object)
                        .map(|o| o.keys().cloned().collect::<Vec<_>>())
                        .unwrap_or_default(),
                );
                fields.sort();
                fields.dedup();
                fields.retain(|c| x.and_then(|v| v.get(c)) != y.and_then(|v| v.get(c)));
                out.push(json!({"secao": f, "id": k, "mudanca": kind, "campos": fields, "antes": x, "depois": y}));
            }
        } else {
            out.push(json!({"secao": f, "mudanca": "alterado", "antes": a, "depois": b}));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn contract() -> Value {
        json!({
            "id": "nova-regra", "titulo": "Nova regra", "objetivo": "Limitar saques.", "escopo": ["carteira"], "naoObjetivos": [],
            "design": "", "decisoes": [{"titulo": "Limite diário", "texto": "Por usuário."}],
            "deltas": [{"capacidade": "carteira/saque", "operacao": "adicionar", "nome": "Limite diário",
                "conteudo": {"enunciado": "O saque DEVE respeitar o limite.", "cenarios": [{"nome": "Acima do limite", "passos": ["QUANDO saco além", "ENTÃO recusa"]}]}}],
            "tarefas": [{"id": "t1", "titulo": "Implementar"}, {"id": "t2", "titulo": "Testar", "depende": ["t1"]}],
        })
    }

    #[test]
    fn normalizes_hashes_and_simulates() {
        let c = normalize_contract(&contract(), true).unwrap();
        let keys: Vec<&String> = c.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            [
                "esquema",
                "id",
                "titulo",
                "objetivo",
                "escopo",
                "naoObjetivos",
                "design",
                "dependencias",
                "decisoes",
                "deltas",
                "tarefas"
            ]
        );
        assert_eq!(c["deltas"][0]["id"], "d1");
        assert_eq!(c["deltas"][0]["requisito"], "limite-diario");
        assert_eq!(
            c["deltas"][0]["conteudo"]["cenarios"][0]["id"],
            "acima-do-limite"
        );
        assert_eq!(c["decisoes"][0]["id"], "dec1");
        let (specs, problems) = simulate(&Specs::new(), &c, "2026-01-01T00:00:00Z", "claude");
        assert!(problems.is_empty(), "{problems:?}");
        let spec = &specs["carteira/saque"];
        assert_eq!(spec["revisao"], 1);
        assert_eq!(spec["requisitos"][0]["revisao"], 1);
        assert_eq!(
            spec["historico"][0]["operacoes"][0]["operacao"],
            "adicionar"
        );
        assert_eq!(normative_items(&c).len(), 6);
    }

    #[test]
    fn reports_every_problem_with_paths() {
        let mut bad = contract();
        bad["deltas"][0]["conteudo"]["enunciado"] = json!("Sem palavra");
        bad["tarefas"][0]["depende"] = json!(["t2"]);
        bad["extra"] = json!(1);
        let e = normalize_contract(&bad, true).unwrap_err();
        let codes: Vec<&str> = e
            .errors
            .as_ref()
            .unwrap()
            .iter()
            .map(|x| x["code"].as_str().unwrap())
            .collect();
        assert_eq!(codes, ["CONTRATO_INVALIDO"], "unknown field raises early");
        bad.as_object_mut().unwrap().remove("extra");
        let e = normalize_contract(&bad, true).unwrap_err();
        let codes: Vec<&str> = e
            .errors
            .as_ref()
            .unwrap()
            .iter()
            .map(|x| x["code"].as_str().unwrap())
            .collect();
        assert_eq!(codes, ["ENUNCIADO_NAO_NORMATIVO", "DEPENDENCIA_CICLICA"]);
        assert_eq!(e.path.as_deref(), Some("deltas[0].conteudo.enunciado"));
    }

    #[test]
    fn modify_requires_declared_scenario_removal_and_matching_base() {
        let c = normalize_contract(&contract(), true).unwrap();
        let (specs, _) = simulate(&Specs::new(), &c, "t", "x");
        let req = &specs["carteira/saque"]["requisitos"][0];
        let mut m = contract();
        m["id"] = json!("muda");
        m["deltas"] = json!([{"capacidade": "carteira/saque", "operacao": "modificar", "requisito": "limite-diario",
            "base": {"revisao": req["revisao"], "hash": req["hash"]},
            "conteudo": {"enunciado": "O saque DEVE respeitar o novo limite.", "cenarios": [{"nome": "Outro", "passos": ["QUANDO x", "ENTÃO y"]}]}}]);
        let m = normalize_contract(&m, true).unwrap();
        let (_, problems) = simulate(&specs, &m, "t", "x");
        assert_eq!(problems[0]["code"], "CENARIO_OMITIDO");
        let mut m2 = m.clone();
        m2["deltas"][0]["cenariosRemovidos"] = json!(["acima-do-limite"]);
        let (out, problems) = simulate(&specs, &m2, "t", "x");
        assert!(problems.is_empty());
        assert_eq!(out["carteira/saque"]["requisitos"][0]["revisao"], 2);
        m2["deltas"][0]["base"]["revisao"] = json!(7);
        assert_eq!(
            simulate(&specs, &m2, "t", "x").1[0]["code"],
            "BASELINE_DIVERGENTE"
        );
    }
}

/// `KG_NORMS_DATA=<legacy data dir> cargo test -p kg-core norms_parity`: every stored contract round-trips through
/// normalization to the same canonical TOON, and the current one hashes to the hash recorded in its state.
#[cfg(test)]
mod parity {
    use super::*;

    #[test]
    fn norms_parity() {
        let Ok(dir) = std::env::var("KG_NORMS_DATA") else {
            return;
        };
        let mut checked = 0;
        let mut failures = Vec::new();
        for project in std::fs::read_dir(&dir).unwrap().flatten() {
            let changes = project.path().join("changes");
            let Ok(list) = std::fs::read_dir(&changes) else {
                continue;
            };
            for change in list.flatten() {
                let base = change.path();
                let mut files = vec![base.join("change.toon")];
                if let Ok(h) = std::fs::read_dir(base.join("historico")) {
                    files.extend(h.flatten().map(|r| r.path().join("change.toon")));
                }
                for f in files {
                    let Ok(text) = std::fs::read_to_string(&f) else {
                        continue;
                    };
                    let raw = toon::decode(&text).unwrap();
                    let strict = normalize_contract(&raw, true);
                    let c = match strict {
                        Ok(c) => c,
                        Err(_) => match normalize_contract(&raw, false) {
                            Ok(c) => c,
                            Err(e) => {
                                failures.push(format!("{}: {}", f.display(), e.message));
                                continue;
                            }
                        },
                    };
                    let out = serialize_contract(&c).unwrap();
                    // a base filled after normalization sits after the content (the legacy appends it too): same map
                    if out != text && toon::decode(&out).unwrap() != raw {
                        failures.push(format!("{}: canonical TOON differs", f.display()));
                    }
                    if f.parent() == Some(base.as_path()) {
                        let st: Value = serde_json::from_str(
                            &std::fs::read_to_string(base.join("estado.json")).unwrap(),
                        )
                        .unwrap();
                        if st["hash"] != json!(sha(&text)) {
                            failures.push(format!("{}: hash differs from the state", f.display()));
                        }
                    }
                    checked += 1;
                }
            }
        }
        eprintln!("checked {checked} contracts");
        assert!(failures.is_empty(), "{failures:#?}");
    }
}
