//! Canvas DSL: the semantic contract validated before a canvas is written or shown (port of the legacy
//! `canvas_dsl.py` and its extensions `canvas_visuais`, `canvas_deep`, `canvas_editorial` and `canvas_norma`).
//!
//! The document vocabulary stays Portuguese (it is stored data shared with the legacy viewer); codes and
//! paths are identical to the legacy validator (`blocos[2].itens[0].rotulo`), messages are English. Rules
//! are declarative closures; one pass rejects extra fields, builds the error path and stops at the first
//! problem. Quality and editorial findings are warnings (`strict` turns editorial ones into an error).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::{KgError, secrets, text};

pub const VERSION: i64 = 1;
pub const MAX_BYTES: usize = 512_000;
const MAX_DEPTH: usize = 16;
const RAW_COLLECTION_MAX: usize = 512;
pub const MAX_BLOCKS: usize = 200;
pub const SYSTEM_FIELDS: [&str; 11] = [
    "id",
    "revisao",
    "criadoEm",
    "atualizadoEm",
    "criadoPor",
    "atualizadoPor",
    "historico",
    "estado",
    "divergencias",
    "impressoes",
    "apoioSuspeito",
];
pub const EDITORIAL: &str = "editorial";
const QUALITY: &str = "quality";
const VERIFIED_WARNINGS: usize = 10;
const MARKERS_IN_TEXT: usize = 10;
pub const PROVENANCES: [&str; 3] = ["verificado", "inferido", "hipotetico"];

pub const INVALID: &str = "DSL_ESQUEMA_INVALIDO";
pub const SYSTEM_FIELD: &str = "DSL_CAMPO_DO_SISTEMA";
pub const DUPLICATE: &str = "DSL_ID_DUPLICADO";
pub const BAD_REFERENCE: &str = "DSL_REFERENCIA_INVALIDA";
pub const LIMIT: &str = "DSL_LIMITE_EXCEDIDO";
pub const VERSION_UNSUPPORTED: &str = "DSL_VERSAO_NAO_SUPORTADA";
pub const SECRET: &str = "DSL_SEGREDO";
pub const PENDING_MARKER: &str = "DSL_MARCADOR_PENDENTE";
pub const EDITORIAL_STRICT: &str = "DSL_EDITORIAL_ESTRITO";

type R = Result<(), KgError>;
pub type Rule = Arc<dyn Fn(&Value, &str, &mut Ctx) -> R + Send + Sync>;
type Check = fn(&Map<String, Value>, &mut Ctx) -> R;

fn rule(f: impl Fn(&Value, &str, &mut Ctx) -> R + Send + Sync + 'static) -> Rule {
    Arc::new(f)
}

fn noop() -> Rule {
    rule(|_, _, _| Ok(()))
}

/// `base.key` (or `key` at the root).
pub fn key(base: &str, k: &str) -> String {
    if base.is_empty() {
        k.to_string()
    } else {
        format!("{base}.{k}")
    }
}

/// `base[i]`.
pub fn idx(base: &str, i: usize) -> String {
    format!("{base}[{i}]")
}

pub fn fail(path: impl Into<String>, message: impl Into<String>, hint: &str, code: &str) -> R {
    let e = KgError::new(code, message).at(path);
    Err(if hint.is_empty() { e } else { e.hint(hint) })
}

fn invalid(path: impl Into<String>, message: impl Into<String>, hint: &str) -> R {
    fail(path, message, hint, INVALID)
}

/// Python-like `repr` for messages.
fn repr(v: &Value) -> String {
    match v {
        Value::String(s) => format!("'{s}'"),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        other => other.to_string(),
    }
}

fn normal(t: &str) -> String {
    text::key(t)
}

fn regexes() -> &'static Regexes {
    static R: OnceLock<Regexes> = OnceLock::new();
    R.get_or_init(|| Regexes {
        id: Regex::new(r"^[a-z0-9][a-z0-9_-]{0,63}$").unwrap(),
        node_id: Regex::new(r"^[a-z0-9-]+:[a-z0-9]+(?:-[a-z0-9]+)*$").unwrap(),
        canvas_id: Regex::new(r"^[a-z0-9]+(?:-[a-z0-9]+)*$").unwrap(),
        marker: Regex::new(r"(?s)\[\[preencher:\s*(.*?)\]\]").unwrap(),
        source_in_text: Regex::new(r"\b(?:codigo|doc|pesquisa|conversa):\S+").unwrap(),
        md_link: Regex::new(r"\]\(\s*([^)\s]+)").unwrap(),
        fenced: Regex::new(r"(?s)```.*?(?:```|\z)|~~~.*?(?:~~~|\z)").unwrap(),
        inline: Regex::new(r"`[^`\n]*`").unwrap(),
        bare_number: Regex::new(r"^[+\-]?\s*[\d.,\s]+$").unwrap(),
        line_range: Regex::new(r"^\d+(-\d+)?$").unwrap(),
    })
}

struct Regexes {
    id: Regex,
    node_id: Regex,
    canvas_id: Regex,
    marker: Regex,
    source_in_text: Regex,
    md_link: Regex,
    fenced: Regex,
    inline: Regex,
    bare_number: Regex,
    line_range: Regex,
}

/// Block, series and other in-document ids (`^[a-z0-9][a-z0-9_-]{0,63}$`).
pub fn is_block_id(id: &str) -> bool {
    regexes().id.is_match(id)
}

pub fn is_canvas_id(id: &str) -> bool {
    id.chars().count() <= 80 && regexes().canvas_id.is_match(id)
}

pub fn is_node_id(id: &str) -> bool {
    regexes().node_id.is_match(id)
}

// ------------------------------------------------------------------ context

/// What the validator knows about the world around the document. `None` means "unknown": the
/// corresponding reference is not checked.
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub nodes: Option<HashSet<String>>,
    pub relation_types: Option<Vec<String>>,
    /// canvas id → its section ids (internal links and trail steps)
    pub canvases: Option<HashMap<String, HashSet<String>>>,
    /// canvases that are trails (a trail cannot be a step of another trail)
    pub trail_canvases: HashSet<String>,
    /// id of the canvas being written (links to itself)
    pub canvas_id: Option<String>,
    pub metrics: Option<HashSet<String>>,
    pub node_titles: HashMap<String, String>,
    pub obsolete_nodes: HashSet<String>,
    pub domains: Option<HashSet<String>>,
    pub allow_system: bool,
    pub strict: bool,
    pub secret_confirmed: bool,
}

pub struct Ctx<'a> {
    pub o: &'a Options,
    block_ids: HashMap<String, String>,
    total_blocks: usize,
    blocks: HashMap<String, Value>,
    pub warnings: Vec<Value>,
}

impl<'a> Ctx<'a> {
    pub fn new(o: &'a Options) -> Self {
        Self {
            o,
            block_ids: HashMap::new(),
            total_blocks: 0,
            blocks: HashMap::new(),
            warnings: Vec::new(),
        }
    }

    fn warn(
        &mut self,
        path: &str,
        message: impl Into<String>,
        hint: &str,
        level: &str,
        code: Option<&str>,
    ) {
        let mut w = json!({"level": level, "path": path, "message": message.into()});
        if let Some(c) = code {
            w["code"] = json!(c);
        }
        if !hint.is_empty() {
            w["hint"] = json!(hint);
        }
        self.warnings.push(w);
    }

    fn quality(&mut self, path: &str, message: impl Into<String>) {
        self.warn(path, message, "", QUALITY, None);
    }

    fn editorial(&mut self, path: &str, code: &str, message: impl Into<String>, hint: &str) {
        self.warn(path, message, hint, EDITORIAL, Some(code));
    }
}

// ------------------------------------------------------------------ rules

fn txt_rule(max: usize, line: bool) -> Rule {
    rule(move |v, c, _| {
        let Some(s) = v.as_str() else {
            return invalid(c, "esperado texto", "Use uma string JSON");
        };
        if s.trim().is_empty() {
            return invalid(
                c,
                "texto vazio",
                "Preencha o campo ou remova-o se for opcional",
            );
        }
        let n = s.chars().count();
        if n > max {
            return fail(
                c,
                format!("texto com {n} caracteres; máximo {max}"),
                "Resuma ou divida o conteúdo",
                LIMIT,
            );
        }
        if line && (s.contains('\n') || s != s.trim()) {
            return invalid(
                c,
                "texto deve ter uma linha, sem espaços nas pontas",
                "Remova quebras de linha e espaços extras",
            );
        }
        Ok(())
    })
}

pub fn txt(max: usize) -> Rule {
    txt_rule(max, false)
}

pub fn line(max: usize) -> Rule {
    txt_rule(max, true)
}

fn text_or_number(max: usize) -> Rule {
    let base = txt(max);
    rule(move |v, c, ctx| match v {
        Value::String(_) => base(v, c, ctx),
        Value::Number(_) => Ok(()),
        _ => invalid(c, "esperado texto ou número", ""),
    })
}

pub fn integer(min: i64, max: i64) -> Rule {
    rule(move |v, c, _| {
        let hint = format!("Use um inteiro entre {min} e {max}");
        let Some(n) = v
            .as_i64()
            .or_else(|| v.as_u64().map(|u| u.min(i64::MAX as u64) as i64))
        else {
            return invalid(c, "esperado número inteiro", &hint);
        };
        if !(min..=max).contains(&n) {
            return invalid(c, format!("valor {n} fora de {min}..{max}"), &hint);
        }
        Ok(())
    })
}

/// A number the way Python prints it: integers bare, floats with a decimal part (`1000000000.0`).
fn fmt_num(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e9 {
        format!("{}", x as i64)
    } else {
        py_float(x)
    }
}

fn py_float(x: f64) -> String {
    let t = format!("{x}");
    if t.contains(['.', 'e', 'E']) {
        t
    } else {
        format!("{t}.0")
    }
}

/// A JSON number as the Python reads it back: `int` or `float`.
fn fmt_json_num(v: &Value, x: f64) -> String {
    if v.is_i64() || v.is_u64() {
        format!("{x:.0}")
    } else {
        py_float(x)
    }
}

pub fn number(min: f64, max: f64, hint: &'static str) -> Rule {
    rule(move |v, c, _| {
        let h = if hint.is_empty() {
            format!("Use um número entre {} e {}", fmt_num(min), fmt_num(max))
        } else {
            hint.to_string()
        };
        let Some(x) = v.as_f64().filter(|x| x.is_finite() && v.is_number()) else {
            return invalid(c, "esperado número finito", &h);
        };
        if !(min..=max).contains(&x) {
            return invalid(
                c,
                format!(
                    "valor {} fora de {}..{}",
                    fmt_json_num(v, x),
                    fmt_num(min),
                    fmt_num(max)
                ),
                &h,
            );
        }
        Ok(())
    })
}

pub fn boolean() -> Rule {
    rule(|v, c, _| {
        if v.is_boolean() {
            Ok(())
        } else {
            invalid(c, "esperado true ou false", "")
        }
    })
}

pub fn one_of(values: &'static [&'static str]) -> Rule {
    rule(move |v, c, _| {
        if v.as_str().is_some_and(|s| values.contains(&s)) {
            Ok(())
        } else {
            invalid(
                c,
                format!("valor inválido: {}", repr(v)),
                &format!("Use: {}", values.join(", ")),
            )
        }
    })
}

pub fn ident() -> Rule {
    rule(|v, c, _| {
        if v.as_str().is_some_and(|s| regexes().id.is_match(s)) {
            Ok(())
        } else {
            invalid(
                c,
                format!("id inválido: {}", repr(v)),
                "Use minúsculas, dígitos, '-' ou '_' (até 64), começando por letra ou dígito",
            )
        }
    })
}

/// A graph node id; existence is checked when the context knows the graph.
pub fn node_id() -> Rule {
    rule(|v, c, ctx| {
        let Some(s) = v.as_str().filter(|s| regexes().node_id.is_match(s)) else {
            return invalid(
                c,
                format!("id de nó inválido: {}", repr(v)),
                "Use o id do grafo no formato <tipo>:<slug>",
            );
        };
        if ctx.o.nodes.as_ref().is_some_and(|n| !n.contains(s)) {
            return fail(
                c,
                format!("nó inexistente no grafo: {s}"),
                "Crie o nó com 'kg_add_node' ou corrija o id",
                BAD_REFERENCE,
            );
        }
        Ok(())
    })
}

/// Canonical form (sorted keys) used for uniqueness.
fn canonical(v: &Value) -> String {
    match v {
        Value::Object(o) => {
            let sorted: BTreeMap<&String, String> =
                o.iter().map(|(k, x)| (k, canonical(x))).collect();
            format!(
                "{{{}}}",
                sorted
                    .iter()
                    .map(|(k, x)| format!("{}:{x}", Value::String((*k).clone())))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        other => other.to_string(),
    }
}

pub fn list(item: Rule, min: usize, max: usize, unique: bool) -> Rule {
    rule(move |v, c, ctx| {
        let Some(a) = v.as_array() else {
            return invalid(c, "esperada uma lista", "Use um array JSON");
        };
        if a.len() < min {
            return invalid(
                c,
                format!("lista com {} itens; mínimo {min}", a.len()),
                "Acrescente itens ou remova o campo",
            );
        }
        if a.len() > max {
            return fail(
                c,
                format!("lista com {} itens; máximo {max}", a.len()),
                "Reduza ou divida os itens",
                LIMIT,
            );
        }
        let mut seen = HashSet::new();
        for (i, x) in a.iter().enumerate() {
            item(x, &idx(c, i), ctx)?;
            if unique && !seen.insert(canonical(x)) {
                return fail(
                    idx(c, i),
                    format!("valor repetido: {}", repr(x)),
                    "Remova a repetição",
                    DUPLICATE,
                );
            }
        }
        Ok(())
    })
}

pub type Fields = Vec<(&'static str, Rule)>;

pub fn object(required: Fields, optional: Fields, verify: Option<Rule>) -> Rule {
    let accepted: Vec<&str> = required
        .iter()
        .chain(optional.iter())
        .map(|(k, _)| *k)
        .collect();
    let accepted = accepted.join(", ");
    let required_names = required
        .iter()
        .map(|(k, _)| *k)
        .collect::<Vec<_>>()
        .join(", ");
    rule(move |v, c, ctx| {
        let Some(o) = v.as_object() else {
            return invalid(c, "esperado um objeto", "Use um objeto JSON");
        };
        for k in o.keys() {
            if !required.iter().chain(optional.iter()).any(|(n, _)| n == k) {
                return invalid(
                    key(c, k),
                    format!("campo desconhecido: {k}"),
                    &format!("Campos aceitos: {accepted}"),
                );
            }
        }
        for (k, r) in &required {
            match o.get(*k) {
                None => {
                    return invalid(
                        key(c, k),
                        format!("campo obrigatório ausente: {k}"),
                        &format!("Campos obrigatórios: {required_names}"),
                    );
                }
                Some(x) => r(x, &key(c, k), ctx)?,
            }
        }
        for (k, r) in &optional {
            if let Some(x) = o.get(*k) {
                r(x, &key(c, k), ctx)?;
            }
        }
        if let Some(f) = &verify {
            f(v, c, ctx)?;
        }
        Ok(())
    })
}

fn obj(required: Fields, optional: Fields) -> Rule {
    object(required, optional, None)
}

fn field<'v>(v: &'v Value, k: &str) -> &'v Value {
    v.get(k).unwrap_or(&Value::Null)
}

fn arr<'v>(v: &'v Value, k: &str) -> &'v [Value] {
    v.get(k)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn s<'v>(v: &'v Value, k: &str) -> &'v str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

/// Unique `field` values in a list (`DSL_ID_DUPLICADO` on the first repeat).
pub fn unique_ids(items: &[Value], path: &str, field_name: &str, label: &str) -> R {
    let mut seen = HashSet::new();
    for (i, x) in items.iter().enumerate() {
        let v = x
            .get(field_name)
            .map(canonical)
            .unwrap_or_else(|| "null".into());
        if !seen.insert(v.clone()) {
            let shown = x
                .get(field_name)
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or(v);
            return fail(
                key(&idx(path, i), field_name),
                format!("duplicate {label}: {shown}"),
                &format!("Use {label}s únicos neste conjunto"),
                DUPLICATE,
            );
        }
    }
    Ok(())
}

fn repeated_labels(items: &[Value], path: &str, field_name: Option<&str>, ctx: &mut Ctx) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (i, x) in items.iter().enumerate() {
        let v = match (x, field_name) {
            (Value::Object(_), Some(f)) => x.get(f),
            (Value::Object(_), None) => None,
            _ => Some(x),
        };
        let Some(t) = v.and_then(Value::as_str) else {
            continue;
        };
        let n = normal(t);
        if let Some(j) = seen.get(&n) {
            let msg = format!("rótulo repetido: '{t}' (igual ao item {j})");
            ctx.quality(&idx(path, i), msg);
            return;
        }
        seen.insert(n, i);
    }
}

fn volume(items: &[Value], path: &str, ctx: &mut Ctx, limit: usize) {
    if items.len() > limit {
        ctx.quality(
            path,
            format!(
                "{} itens; considere dividir (mais de {limit} prejudica a leitura)",
                items.len()
            ),
        );
    }
}

// ------------------------------------------------------------------ blocks

struct BlockDef {
    required: Fields,
    optional: Fields,
    verify: Option<Rule>,
    common: bool,
}

struct Registry {
    blocks: BTreeMap<&'static str, BlockDef>,
    common: Fields,
    top_required: Fields,
    top_optional: Fields,
    checks: Vec<Check>,
}

fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(build_registry)
}

pub fn block_types() -> Vec<&'static str> {
    registry().blocks.keys().copied().collect()
}

/// Names of the `visual` block patterns.
pub fn visual_patterns() -> &'static [&'static str] {
    visual::NAMES
}

/// Node ids cited anywhere in a canvas (top, cards, `grafo` blocks, diagrams, deep claims), unique and in
/// document order.
pub fn cited_nodes(doc: &Value) -> Vec<String> {
    fn visit(v: &Value, key: &str, out: &mut Vec<String>) {
        match v {
            Value::Object(o) => {
                if o.get("tipo").and_then(Value::as_str) == Some("grafo")
                    && let Some(a) = o.get("nos").and_then(Value::as_array)
                {
                    out.extend(a.iter().filter_map(Value::as_str).map(str::to_string));
                }
                for (k, x) in o {
                    if SYSTEM_FIELDS.contains(&k.as_str()) || k == "fontes" {
                        continue;
                    }
                    if k == "no"
                        && let Some(s) = x.as_str()
                    {
                        out.push(s.to_string());
                        continue;
                    }
                    if k == "nos"
                        && key == "alegacao"
                        && let Some(a) = x.as_array()
                    {
                        out.extend(a.iter().filter_map(Value::as_str).map(str::to_string));
                        continue;
                    }
                    visit(x, if k == "alegacoes" { "alegacao" } else { "" }, out);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| visit(x, key, out)),
            _ => {}
        }
    }
    let mut out: Vec<String> = doc
        .get("nos")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let rest: Map<String, Value> = doc
        .as_object()
        .map(|o| {
            o.iter()
                .filter(|(k, _)| k.as_str() != "nos")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default();
    visit(&Value::Object(rest), "", &mut out);
    let mut seen = HashSet::new();
    out.retain(|x| is_node_id(x) && seen.insert(x.clone()));
    out
}

pub fn blocks_rule(min: usize, max: usize) -> Rule {
    list(rule(validate_block), min, max, false)
}

fn validate_block(b: &Value, c: &str, ctx: &mut Ctx) -> R {
    let Some(o) = b.as_object() else {
        return invalid(c, "expected a block (object)", "");
    };
    let Some(id_value) = o.get("id") else {
        return invalid(
            key(c, "id"),
            "bloco sem id",
            "Todo bloco precisa de um id estável",
        );
    };
    ident()(id_value, &key(c, "id"), ctx)?;
    let id = id_value.as_str().unwrap_or_default().to_string();
    if let Some(prev) = ctx.block_ids.get(&id) {
        return fail(
            key(c, "id"),
            format!("id de bloco duplicado: {id} (já usado em {prev})"),
            "Ids de blocos são únicos no documento, inclusive em filhos",
            DUPLICATE,
        );
    }
    let reg = registry();
    let kind = o.get("tipo").and_then(Value::as_str).unwrap_or_default();
    let Some(def) = reg.blocks.get(kind) else {
        let shown = o.get("tipo").map(repr).unwrap_or_else(|| "None".into());
        return invalid(
            key(c, "tipo"),
            format!("tipo de bloco desconhecido: {shown}"),
            &format!("Use: {}", block_types().join(", ")),
        );
    };
    ctx.block_ids.insert(id.clone(), c.to_string());
    ctx.blocks.insert(id, b.clone());
    ctx.total_blocks += 1;
    if ctx.total_blocks > MAX_BLOCKS {
        return fail(
            c,
            format!("mais de {MAX_BLOCKS} blocos no documento"),
            "Divida em seções ou em outro canvas",
            LIMIT,
        );
    }
    let mut optional: Fields = if def.common {
        reg.common.clone()
    } else {
        Vec::new()
    };
    for (k, r) in &def.optional {
        match optional.iter_mut().find(|(n, _)| n == k) {
            Some(slot) => slot.1 = r.clone(),
            None => optional.push((k, r.clone())),
        }
    }
    let mut required: Fields = vec![("id", noop()), ("tipo", noop())];
    required.extend(def.required.iter().cloned());
    optional.retain(|(k, _)| !required.iter().any(|(n, _)| n == k));
    obj(required, optional)(b, c, ctx)?;
    if let Some(v) = &def.verify {
        v(b, c, ctx)?;
    }
    Ok(())
}

fn md(max: usize) -> Rule {
    txt(max) // Markdown is text; the reader sanitizes
}

fn with_items(label_field: Option<&'static str>) -> Rule {
    rule(move |b, c, ctx| {
        let items = arr(b, "itens");
        repeated_labels(items, &key(c, "itens"), label_field, ctx);
        volume(items, &key(c, "itens"), ctx, 12);
        Ok(())
    })
}

fn tree_node(v: &Value, c: &str, ctx: &mut Ctx) -> R {
    obj(
        vec![("rotulo", txt(200))],
        vec![
            ("detalhes", txt(1000)),
            ("filhos", list(rule(tree_node), 0, 24, false)),
        ],
    )(v, c, ctx)
}

fn block(
    reg: &mut BTreeMap<&'static str, BlockDef>,
    kind: &'static str,
    required: Fields,
    optional: Fields,
    verify: Option<Rule>,
) {
    reg.insert(
        kind,
        BlockDef {
            required,
            optional,
            verify,
            common: true,
        },
    );
}

fn build_registry() -> Registry {
    let mut b = BTreeMap::new();
    block(&mut b, "markdown", vec![("texto", md(20000))], vec![], None);
    block(
        &mut b,
        "cabecalho",
        vec![("texto", line(200))],
        vec![("nivel", integer(1, 4))],
        None,
    );
    block(
        &mut b,
        "destaque",
        vec![("titulo", txt(200))],
        vec![("subtitulo", txt(300)), ("texto", md(2000))],
        None,
    );
    block(
        &mut b,
        "aviso",
        vec![("texto", md(4000))],
        vec![(
            "variante",
            one_of(&["info", "sucesso", "atencao", "perigo"]),
        )],
        None,
    );
    block(
        &mut b,
        "lista",
        vec![("itens", list(txt(500), 1, 64, false))],
        vec![("ordenada", boolean())],
        Some(with_items(None)),
    );
    block(
        &mut b,
        "checklist",
        vec![(
            "itens",
            list(
                obj(
                    vec![("id", ident()), ("rotulo", txt(300))],
                    vec![("detalhes", txt(1000))],
                ),
                1,
                100,
                false,
            ),
        )],
        vec![],
        Some(rule(|b, c, ctx| {
            let items = arr(b, "itens");
            unique_ids(items, &key(c, "itens"), "id", "id de item")?;
            repeated_labels(items, &key(c, "itens"), Some("rotulo"), ctx);
            volume(items, &key(c, "itens"), ctx, 20);
            Ok(())
        })),
    );
    block(
        &mut b,
        "tabela",
        vec![
            ("colunas", list(txt(120), 1, 12, false)),
            (
                "linhas",
                list(list(text_or_number(1000), 0, 12, false), 0, 100, false),
            ),
        ],
        vec![("legenda", txt(300))],
        Some(rule(|b, c, _| {
            let width = arr(b, "colunas").len();
            for (i, row) in arr(b, "linhas").iter().enumerate() {
                let n = row.as_array().map(Vec::len).unwrap_or(0);
                if n != width {
                    return invalid(
                        idx(&key(c, "linhas"), i),
                        format!("linha com {n} células; esperado {width}"),
                        &format!("Cada linha precisa ter {width} células, como 'colunas'"),
                    );
                }
            }
            Ok(())
        })),
    );
    block(
        &mut b,
        "codigo",
        vec![("codigo", txt(20000))],
        vec![("linguagem", line(40)), ("arquivo", line(300))],
        None,
    );
    block(
        &mut b,
        "metrica",
        vec![("rotulo", txt(120)), ("valor", text_or_number(60))],
        vec![
            ("variacao", txt(40)),
            ("contexto", txt(300)),
            ("tendencia", one_of(&["alta", "baixa", "estavel"])),
        ],
        None,
    );
    block(
        &mut b,
        "cartoes",
        vec![(
            "itens",
            list(
                obj(
                    vec![("titulo", txt(200))],
                    vec![("texto", md(2000)), ("no", node_id()), ("rotulo", txt(60))],
                ),
                1,
                24,
                false,
            ),
        )],
        vec![],
        Some(with_items(Some("titulo"))),
    );
    block(
        &mut b,
        "etapas",
        vec![(
            "itens",
            list(
                obj(vec![("titulo", txt(200))], vec![("texto", md(2000))]),
                1,
                24,
                false,
            ),
        )],
        vec![],
        Some(with_items(Some("titulo"))),
    );
    block(
        &mut b,
        "comparacao",
        vec![(
            "colunas",
            list(
                obj(
                    vec![("titulo", txt(200))],
                    vec![
                        ("itens", list(txt(500), 0, 24, false)),
                        ("texto", md(2000)),
                        ("destaque", boolean()),
                    ],
                ),
                2,
                4,
                false,
            ),
        )],
        vec![],
        Some(rule(|b, c, ctx| {
            repeated_labels(arr(b, "colunas"), &key(c, "colunas"), Some("titulo"), ctx);
            Ok(())
        })),
    );
    block(
        &mut b,
        "abas",
        vec![(
            "abas",
            list(
                obj(
                    vec![
                        ("id", ident()),
                        ("titulo", txt(120)),
                        ("blocos", blocks_rule(1, 40)),
                    ],
                    vec![],
                ),
                2,
                8,
                false,
            ),
        )],
        vec![],
        Some(rule(|b, c, ctx| {
            unique_ids(arr(b, "abas"), &key(c, "abas"), "id", "id de aba")?;
            repeated_labels(arr(b, "abas"), &key(c, "abas"), Some("titulo"), ctx);
            Ok(())
        })),
    );
    block(
        &mut b,
        "sanfona",
        vec![(
            "itens",
            list(
                obj(
                    vec![
                        ("id", ident()),
                        ("titulo", txt(200)),
                        ("blocos", blocks_rule(1, 40)),
                    ],
                    vec![],
                ),
                1,
                24,
                false,
            ),
        )],
        vec![],
        Some(rule(|b, c, _| {
            unique_ids(arr(b, "itens"), &key(c, "itens"), "id", "id de item")
        })),
    );
    block(
        &mut b,
        "arvore",
        vec![("raiz", rule(tree_node))],
        vec![],
        None,
    );
    block(
        &mut b,
        "grade",
        vec![("blocos", blocks_rule(1, 12))],
        vec![],
        None,
    );
    block(
        &mut b,
        "grafo",
        vec![("nos", list(node_id(), 1, 40, true))],
        vec![
            ("profundidade", integer(0, 2)),
            ("relacoes", list(txt(60), 0, 20, true)),
        ],
        Some(rule(|b, c, ctx| {
            if let Some(types) = &ctx.o.relation_types {
                for (i, r) in arr(b, "relacoes").iter().enumerate() {
                    if !r.as_str().is_some_and(|r| types.iter().any(|t| t == r)) {
                        return invalid(
                            idx(&key(c, "relacoes"), i),
                            format!("tipo de relação desconhecido: {}", repr(r)),
                            &format!("Use: {}", types.join(", ")),
                        );
                    }
                }
            }
            Ok(())
        })),
    );
    b.insert(
        "visual",
        BlockDef {
            required: vec![("padrao", rule(|v, c, ctx| one_of(visual::NAMES)(v, c, ctx)))],
            optional: vec![
                ("dados", noop()),
                ("medicoes", noop()),
                ("titulo", txt(200)),
                ("importancia", one_of(&["primaria", "secundaria", "apoio"])),
                (
                    "apresentacao",
                    obj(
                        vec![],
                        vec![
                            (
                                "densidade",
                                one_of(&["compacta", "confortavel", "espacosa"]),
                            ),
                            ("enfase", one_of(&["equilibrada", "foco"])),
                        ],
                    ),
                ),
            ],
            verify: Some(rule(visual::verify)),
            common: false,
        },
    );
    block(
        &mut b,
        "diagrama",
        diagram::required(),
        diagram::optional(),
        Some(rule(diagram::verify)),
    );
    block(
        &mut b,
        "norma",
        vec![
            ("visao", one_of(norm::VIEWS)),
            ("itens", list(rule(norm::item), 0, 200, true)),
        ],
        vec![],
        None,
    );

    let common: Fields = vec![
        ("titulo", txt(200)),
        ("importancia", one_of(&["primaria", "secundaria", "apoio"])),
        (
            "composicao",
            one_of(&[
                "auto",
                "linha",
                "grade",
                "pilha",
                "foco",
                "dividida",
                "assimetrica",
            ]),
        ),
        (
            "densidade",
            one_of(&["compacta", "confortavel", "espacosa"]),
        ),
        ("span", integer(1, 4)),
    ];
    let top_required: Fields = vec![("versao", integer(1, 1)), ("titulo", line(200))];
    let top_optional: Fields = vec![
        ("descricao", txt(600)),
        (
            "tema",
            one_of(&[
                "grafite",
                "papel",
                "forja",
                "ultravioleta",
                "acido",
                "pergaminho",
                "algodao-doce",
                "maresia",
            ]),
        ),
        ("blocos", blocks_rule(0, MAX_BLOCKS)),
        ("secoes", list(rule(section), 1, 24, false)),
        ("nos", list(node_id(), 0, 64, true)),
        ("fontes", list(rule(source), 0, 64, false)),
        ("tags", list(line(40), 0, 20, true)),
        ("trilha", rule(trail)),
        ("apresentacao", rule(presentation)),
        ("semantica", rule(semantics)),
        ("roteiro", script::rule_top()),
        ("documentacao", rule(deep::documentation)),
        (
            "mudanca",
            obj(
                vec![
                    ("id", line(80)),
                    ("revisao", integer(1, 1_000_000)),
                    ("hash", line(80)),
                ],
                vec![],
            ),
        ),
    ];
    Registry {
        blocks: b,
        common,
        top_required,
        top_optional,
        checks: vec![script::verify, editorial::verify, norm::requires_change],
    }
}

// ------------------------------------------------------------------ document

fn section(v: &Value, c: &str, ctx: &mut Ctx) -> R {
    obj(
        vec![("id", ident()), ("titulo", txt(200))],
        vec![
            ("lead", txt(600)),
            ("pergunta", txt(300)),
            ("blocos", blocks_rule(0, MAX_BLOCKS)),
        ],
    )(v, c, ctx)?;
    let bl = arr(v, "blocos");
    if bl.len() == 1
        && s(&bl[0], "tipo") == "cabecalho"
        && normal(s(&bl[0], "texto")) == normal(s(v, "titulo"))
    {
        ctx.quality(c, "seção com um único bloco que só repete o título");
    }
    Ok(())
}

fn source(v: &Value, c: &str, _: &mut Ctx) -> R {
    if let Some(t) = v.as_str() {
        return if t.trim().is_empty() {
            invalid(c, "fonte vazia", "")
        } else {
            Ok(())
        };
    }
    if !v
        .get("tipo")
        .and_then(Value::as_str)
        .is_some_and(|t| ["codigo", "doc", "pesquisa", "conversa"].contains(&t))
    {
        return invalid(
            c,
            "fonte inválida",
            "Use a notação curta (codigo:<repo>:<caminho>[:N-M], doc:..., pesquisa:..., conversa:...) ou um objeto com 'tipo'",
        );
    }
    Ok(())
}

fn trail(v: &Value, c: &str, ctx: &mut Ctx) -> R {
    let Some(o) = v.as_object() else {
        return invalid(
            c,
            "esperado um objeto",
            "Use um objeto com publico e passos",
        );
    };
    let accepted = ["publico", "dominio", "passos"];
    if let Some(extra) = o.keys().filter(|k| !accepted.contains(&k.as_str())).min() {
        return invalid(
            key(c, extra),
            "campo desconhecido",
            "Campos aceitos: publico, dominio, passos",
        );
    }
    let Some(audience) = o.get("publico") else {
        return invalid(
            key(c, "publico"),
            "campo obrigatório ausente",
            "Use iniciante, intermediario ou avancado",
        );
    };
    one_of(&["iniciante", "intermediario", "avancado"])(audience, &key(c, "publico"), ctx)?;
    if let Some(d) = o.get("dominio") {
        line(80)(d, &key(c, "dominio"), ctx)?;
        if let Some(domains) = &ctx.o.domains {
            let d = d.as_str().unwrap_or_default();
            if !domains.contains(d) {
                let mut all: Vec<_> = domains.iter().cloned().collect();
                all.sort();
                let shown = if all.is_empty() {
                    "(nenhum)".to_string()
                } else {
                    all.join(", ")
                };
                return fail(
                    key(c, "dominio"),
                    format!("domínio inexistente: {d}"),
                    &format!("Use um domínio do schema: {shown}"),
                    BAD_REFERENCE,
                );
            }
        }
    }
    let steps = o
        .get("passos")
        .and_then(Value::as_array)
        .filter(|a| (2..=30).contains(&a.len()));
    let Some(steps) = steps else {
        return fail(
            key(c, "passos"),
            "a trilha deve ter de 2 a 30 passos",
            "Acrescente ou remova passos",
            LIMIT,
        );
    };
    let step_fields = ["id", "canvas", "secao", "no", "porque", "minutos"];
    let mut ids = HashSet::new();
    for (i, step) in steps.iter().enumerate() {
        let sc = idx(&key(c, "passos"), i);
        let Some(so) = step.as_object() else {
            return invalid(
                &sc,
                "esperado um objeto",
                "Use id, porque e um alvo canvas ou no",
            );
        };
        if let Some(extra) = so
            .keys()
            .filter(|k| !step_fields.contains(&k.as_str()))
            .min()
        {
            return invalid(
                key(&sc, extra),
                "campo desconhecido",
                "Use id, canvas, secao, no, porque e minutos",
            );
        }
        for (f, r) in [("id", ident()), ("porque", txt(280))] {
            let Some(x) = so.get(f) else {
                return invalid(
                    key(&sc, f),
                    "campo obrigatório ausente",
                    &format!("Fill {f}"),
                );
            };
            r(x, &key(&sc, f), ctx)?;
        }
        let id = s(step, "id").to_string();
        if !ids.insert(id.clone()) {
            return fail(
                key(&sc, "id"),
                format!("id de passo duplicado: {id}"),
                "Use ids únicos",
                DUPLICATE,
            );
        }
        let (has_canvas, has_node) = (so.contains_key("canvas"), so.contains_key("no"));
        if has_canvas == has_node {
            return invalid(
                &sc,
                "cada passo deve apontar para exatamente um canvas ou nó",
                "Informe canvas ou no, nunca ambos",
            );
        }
        if let Some(m) = so.get("minutos") {
            integer(1, 120)(m, &key(&sc, "minutos"), ctx)?;
        }
        if has_canvas {
            ident()(&so["canvas"], &key(&sc, "canvas"), ctx)?;
            let target = s(step, "canvas");
            if ctx.o.canvas_id.as_deref() == Some(target) || ctx.o.trail_canvases.contains(target) {
                return fail(
                    key(&sc, "canvas"),
                    "uma trilha não pode ser passo de outra trilha",
                    "Aponte para um canvas de conteúdo",
                    BAD_REFERENCE,
                );
            }
            if ctx
                .o
                .canvases
                .as_ref()
                .is_some_and(|cs| !cs.contains_key(target))
            {
                return fail(
                    key(&sc, "canvas"),
                    format!("canvas inexistente: {target}"),
                    "Confira o id com 'canvas_list'",
                    BAD_REFERENCE,
                );
            }
            if let Some(sec) = so.get("secao") {
                ident()(sec, &key(&sc, "secao"), ctx)?;
                if let Some(cs) = &ctx.o.canvases {
                    let sections = cs.get(target).cloned().unwrap_or_default();
                    let sec = sec.as_str().unwrap_or_default();
                    if !sections.contains(sec) {
                        let mut all: Vec<_> = sections.into_iter().collect();
                        all.sort();
                        let shown = if all.is_empty() {
                            "(nenhuma)".to_string()
                        } else {
                            all.join(", ")
                        };
                        return fail(
                            key(&sc, "secao"),
                            format!("seção inexistente: {sec}"),
                            &format!("Seções disponíveis: {shown}"),
                            BAD_REFERENCE,
                        );
                    }
                }
            }
        } else {
            if so.contains_key("secao") {
                return invalid(
                    key(&sc, "secao"),
                    "seção só se aplica a passos de canvas",
                    "Use canvas com secao ou remova secao",
                );
            }
            node_id()(&so["no"], &key(&sc, "no"), ctx)?;
            let n = s(step, "no");
            if ctx.o.obsolete_nodes.contains(n) {
                return fail(
                    key(&sc, "no"),
                    format!("nó obsoleto: {n}"),
                    "Aponte para um nó atual",
                    BAD_REFERENCE,
                );
            }
        }
    }
    Ok(())
}

const ROLES: &[&str] = &["conceito", "mecanismo", "evidencia", "risco", "conclusao"];

fn semantics(v: &Value, c: &str, ctx: &mut Ctx) -> R {
    let term = rule(|v, c, ctx| {
        obj(vec![("texto", line(120)), ("papel", one_of(ROLES))], vec![])(v, c, ctx)?;
        if s(v, "texto").chars().count() < 2 {
            return invalid(
                key(c, "texto"),
                "termo com menos de 2 caracteres",
                "Use expressões de 2 a 120 caracteres",
            );
        }
        Ok(())
    });
    obj(vec![("termos", list(term, 0, 24, false))], vec![])(v, c, ctx)?;
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (i, t) in arr(v, "termos").iter().enumerate() {
        let n = normal(s(t, "texto"));
        if let Some(j) = seen.get(&n) {
            return fail(
                key(&idx(&key(c, "termos"), i), "texto"),
                format!("termo repetido: '{}' (igual ao termo {j})", s(t, "texto")),
                "Cada expressão aparece uma vez, com um único papel",
                DUPLICATE,
            );
        }
        seen.insert(n, i);
    }
    Ok(())
}

/// `foco` turns on one-section-at-a-time reading; `perfil` is legacy (guiado → foco) and warns.
fn presentation(v: &Value, c: &str, ctx: &mut Ctx) -> R {
    obj(
        vec![],
        vec![
            ("foco", boolean()),
            ("perfil", one_of(&["guiado", "explorar", "visao-geral"])),
        ],
    )(v, c, ctx)?;
    if v.get("foco").is_some() && v.get("perfil").is_some() {
        return invalid(
            key(c, "perfil"),
            "'perfil' e 'foco' juntos",
            "Use só 'foco' (o 'perfil' é legado)",
        );
    }
    if let Some(p) = v.get("perfil").and_then(Value::as_str) {
        let suggestion = match p {
            "guiado" => r#"{"foco": true}"#,
            "visao-geral" => "{} (o índice já resume as seções)",
            _ => "{}",
        };
        ctx.quality(
            &key(c, "perfil"),
            format!("'perfil' é legado; use apresentacao {suggestion}"),
        );
    }
    Ok(())
}

fn check_limits(v: &Value, path: &str, depth: usize) -> R {
    if depth > MAX_DEPTH {
        return fail(
            path,
            "aninhamento profundo demais",
            &format!("Reduza para até {MAX_DEPTH} níveis"),
            LIMIT,
        );
    }
    match v {
        Value::Array(a) => {
            if a.len() > RAW_COLLECTION_MAX {
                return fail(
                    path,
                    format!("coleção com {} itens", a.len()),
                    "Divida a coleção",
                    LIMIT,
                );
            }
            for (i, x) in a.iter().enumerate() {
                check_limits(x, &idx(path, i), depth + 1)?;
            }
        }
        Value::Object(o) => {
            for (k, x) in o {
                check_limits(x, &key(path, k), depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Size as the legacy measures it: `json.dumps(ensure_ascii=False, sort_keys=True)` in UTF-8 bytes.
pub fn size_bytes(v: &Value) -> usize {
    match v {
        Value::Null => 4,
        Value::Bool(true) => 4,
        Value::Bool(false) => 5,
        Value::Number(n) => n.to_string().len(),
        Value::String(s) => Value::String(s.clone()).to_string().len(),
        Value::Array(a) => {
            2 + a.iter().map(size_bytes).sum::<usize>() + 2 * a.len().saturating_sub(1)
        }
        Value::Object(o) => {
            2 + o
                .iter()
                .map(|(k, x)| Value::String(k.clone()).to_string().len() + 2 + size_bytes(x))
                .sum::<usize>()
                + 2 * o.len().saturating_sub(1)
        }
    }
}

fn is_code_block(v: &Value) -> bool {
    let t = s(v, "tipo");
    t == "codigo" || (t == "visual" && s(v, "padrao") == "codigo-anotado")
}

/// `[[preencher: ...]]` markers in any text except `codigo` and `codigo-anotado` blocks: `{path, description}` in document order.
pub fn markers(v: &Value, path: &str) -> Vec<Value> {
    let mut out = Vec::new();
    if v.is_object() && is_code_block(v) {
        return out; // code blocks document the DSL (the marker included)
    }
    match v {
        Value::String(t) => {
            for m in regexes().marker.captures_iter(t) {
                out.push(json!({"path": path, "description": text::squash(&m[1])}));
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                out.extend(markers(x, &idx(path, i)));
            }
        }
        Value::Object(o) => {
            for (k, x) in o {
                out.extend(markers(x, &key(path, k)));
            }
        }
        _ => {}
    }
    out
}

fn require_no_markers(body: &Value) -> R {
    let found = markers(body, "");
    if found.is_empty() {
        return Ok(());
    }
    let shown = &found[..found.len().min(MARKERS_IN_TEXT)];
    let rest = found.len() - shown.len();
    let more = if rest > 0 {
        format!(" (e mais {rest}; veja 'erros')")
    } else {
        String::new()
    };
    let path_of = |a: &Value| s(a, "path").to_string();
    let short = |a: &Value| {
        let d = s(a, "description");
        match d.split_once(" — ") {
            Some((_, tail)) if d.starts_with(s(a, "path")) => tail.to_string(),
            _ => d.to_string(),
        }
    };
    let message = format!(
        "{} marcador(es) [[preencher: ...]] sem preencher: {}{more}",
        found.len(),
        shown.iter().map(path_of).collect::<Vec<_>>().join(", ")
    );
    let hint = format!(
        "Substitua cada marcador pelo conteúdo real: {}{more}",
        shown
            .iter()
            .map(|a| format!("{} = {}", path_of(a), short(a)))
            .collect::<Vec<_>>()
            .join("; ")
    );
    Err(KgError::new(PENDING_MARKER, message)
        .at(path_of(&found[0]))
        .hint(hint)
        .with_errors(found))
}

/// Validates an agent document. Returns the warnings (quality and editorial); the first error stops.
///
/// `[[preencher: ...]]` markers are an error (`DSL_MARCADOR_PENDENTE`). With `strict`, editorial warnings
/// are an error too (`DSL_EDITORIAL_ESTRITO`, all of them in `errors`).
pub fn validate(doc: &Value, o: &Options) -> Result<Vec<Value>, KgError> {
    let Some(map) = doc.as_object() else {
        return fail(
            "",
            "o canvas deve ser um objeto JSON",
            r#"Send {"versao":1,"titulo":...,"blocos":[...]}"#,
            INVALID,
        )
        .map(|_| vec![]);
    };
    if size_bytes(doc) > MAX_BYTES {
        fail(
            "",
            format!("documento com mais de {MAX_BYTES} bytes"),
            "Divida em vários canvases ou numa coleção deep",
            LIMIT,
        )?;
    }
    check_limits(doc, "", 0)?;
    if !o.allow_system {
        for f in SYSTEM_FIELDS {
            if map.contains_key(f) {
                fail(
                    f,
                    format!("'{f}' é atribuído pelo kg, não pelo agente"),
                    "Remova o campo; o id vai em --id e a revisão em --revisao",
                    SYSTEM_FIELD,
                )?;
            }
        }
    }
    let body: Map<String, Value> = map
        .iter()
        .filter(|(k, _)| !SYSTEM_FIELDS.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if let Some(n) = body.get("versao").and_then(Value::as_i64)
        && n != VERSION
    {
        fail(
            "versao",
            format!("versão {n} não suportada"),
            &format!("Use versao {VERSION}"),
            VERSION_UNSUPPORTED,
        )?;
    }
    let body_value = Value::Object(body.clone());
    require_no_markers(&body_value)?;
    let mut ctx = Ctx::new(o);
    let reg = registry();
    obj(reg.top_required.clone(), reg.top_optional.clone())(&body_value, "", &mut ctx)?;
    unique_ids(arr(&body_value, "secoes"), "secoes", "id", "id de seção")?;
    let has_blocks = !arr(&body_value, "blocos").is_empty()
        || arr(&body_value, "secoes")
            .iter()
            .any(|s| !arr(s, "blocos").is_empty());
    if !has_blocks {
        invalid(
            "blocos",
            "documento sem blocos",
            "Inclua ao menos um bloco em 'blocos' ou numa seção",
        )?;
    }
    for check in &reg.checks {
        check(&body, &mut ctx)?;
    }
    if !o.secret_confirmed {
        let scanned: Map<String, Value> = body
            .iter()
            .filter(|(k, _)| k.as_str() != "fontes")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if let Some((path, kind)) = secrets::scan(&Value::Object(scanned)).into_iter().next() {
            fail(
                path,
                format!("possível segredo ({kind})"),
                secrets::HINT,
                SECRET,
            )?;
        }
    }
    if arr(&body_value, "nos").is_empty() {
        ctx.quality(
            "nos",
            "canvas sem nós do grafo; ligue-o com 'nos' para que seja encontrado a partir do grafo",
        );
    }
    if o.strict {
        let editorial: Vec<Value> = ctx
            .warnings
            .iter()
            .filter(|w| w["level"] == EDITORIAL)
            .cloned()
            .collect();
        if let Some(first) = editorial.first() {
            let hint = first
                .get("hint")
                .and_then(Value::as_str)
                .unwrap_or("Corrija os avisos editoriais ou valide sem 'estrito'")
                .to_string();
            return Err(KgError::new(
                EDITORIAL_STRICT,
                format!(
                    "{} aviso(s) editorial(is) no modo estrito; o primeiro: {}",
                    editorial.len(),
                    s(first, "message")
                ),
            )
            .at(s(first, "path"))
            .hint(hint)
            .with_errors(editorial));
        }
    }
    Ok(ctx.warnings)
}

/// Every readable text of the document (for search), without metadata or sources.
pub fn texts(doc: &Value) -> Vec<String> {
    const SKIP: &[&str] = &[
        "id",
        "tipo",
        "no",
        "variante",
        "composicao",
        "densidade",
        "importancia",
        "padrao",
        "natureza",
        "procedencia",
        "linguagem",
        "hash",
        "commit",
    ];
    fn visit(v: &Value, k: &str, out: &mut Vec<String>) {
        match v {
            Value::String(t) if !SKIP.contains(&k) => out.push(t.clone()),
            Value::Object(o) => {
                for (key, x) in o {
                    if SYSTEM_FIELDS.contains(&key.as_str()) || key == "fontes" {
                        continue;
                    }
                    visit(x, key, out);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| visit(x, k, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    visit(doc, "", &mut out);
    out
}

// ------------------------------------------------------------------ visual patterns

mod visual {
    use super::*;

    pub const NAMES: &[&str] = &[
        "anatomia",
        "matriz",
        "maquina-estados",
        "vista-explodida",
        "sequencia",
        "causa-efeito",
        "espectro",
        "antes-depois",
        "arvore-decisao",
        "fluxo-dados",
        "codigo-anotado",
        "linha-tempo",
        "barras",
        "linhas",
        "area",
        "pizza",
        "dispersao",
        "histograma",
    ];

    fn provenance() -> Rule {
        one_of(&PROVENANCES)
    }

    /// An entity: `{id, rotulo, ...required}` plus `{detalhes, procedencia, ...optional}`.
    fn ent(required: Fields, optional: Fields) -> Rule {
        let mut r: Fields = vec![("id", ident()), ("rotulo", txt(200))];
        r.extend(required);
        let mut o: Fields = vec![("detalhes", txt(2000)), ("procedencia", provenance())];
        o.extend(optional);
        obj(r, o)
    }

    /// A relation: `{id, de, para, ...required}` plus `{rotulo, detalhes, procedencia, ...optional}`.
    fn rel(required: Fields, optional: Fields) -> Rule {
        let mut base: Fields = vec![
            ("rotulo", txt(200)),
            ("detalhes", txt(2000)),
            ("procedencia", provenance()),
        ];
        base.extend(optional);
        base.retain(|(k, _)| !required.iter().any(|(n, _)| n == k));
        let mut r: Fields = vec![("id", ident()), ("de", ident()), ("para", ident())];
        r.extend(required);
        obj(r, base)
    }

    fn axis() -> Rule {
        obj(
            vec![("rotulo", txt(120)), ("baixo", txt(80)), ("alto", txt(80))],
            vec![],
        )
    }

    fn pos() -> Rule {
        number(
            0.0,
            1.0,
            "Posições são conceituais, entre 0 e 1 (não são medidas nem pixels)",
        )
    }

    pub fn ids(list: &[Value]) -> BTreeSet<String> {
        list.iter()
            .filter_map(|x| x.get("id").and_then(Value::as_str))
            .map(str::to_string)
            .collect()
    }

    fn refs(
        relations: &[Value],
        path: &str,
        from: &BTreeSet<String>,
        to: Option<&BTreeSet<String>>,
        allow_self: bool,
    ) -> R {
        let to = to.unwrap_or(from);
        for (i, r) in relations.iter().enumerate() {
            for (f, valid) in [("de", from), ("para", to)] {
                let v = s(r, f);
                if !valid.contains(v) {
                    let shown = if valid.is_empty() {
                        "(nenhum)".to_string()
                    } else {
                        valid.iter().cloned().collect::<Vec<_>>().join(", ")
                    };
                    return fail(
                        key(&idx(path, i), f),
                        format!("referência inexistente: {v}"),
                        &format!("Use um id declarado neste visual: {shown}"),
                        BAD_REFERENCE,
                    );
                }
            }
            if !allow_self && s(r, "de") == s(r, "para") {
                return invalid(
                    idx(path, i),
                    "ligação de um elemento a ele mesmo",
                    "Remova a autoligação",
                );
            }
        }
        Ok(())
    }

    fn acyclic(relations: &[(String, String, String)], path: &str) -> R {
        let mut adj: BTreeMap<&str, Vec<(&str, usize)>> = BTreeMap::new();
        for (i, (from, to, _)) in relations.iter().enumerate() {
            adj.entry(from).or_default().push((to, i));
        }
        let mut state: HashMap<&str, u8> = HashMap::new();
        fn visit<'a>(
            n: &'a str,
            adj: &BTreeMap<&'a str, Vec<(&'a str, usize)>>,
            state: &mut HashMap<&'a str, u8>,
            rels: &[(String, String, String)],
            path: &str,
        ) -> R {
            state.insert(n, 1);
            for (v, i) in adj.get(n).cloned().unwrap_or_default() {
                if state.get(v) == Some(&1) {
                    return invalid(
                        idx(path, i),
                        format!("ciclo: a ligação {} fecha um ciclo", rels[i].2),
                        "Este padrão não aceita ciclos; remova a ligação ou use outro padrão",
                    );
                }
                if !state.contains_key(v) {
                    visit(v, adj, state, rels, path)?;
                }
            }
            state.insert(n, 2);
            Ok(())
        }
        let keys: Vec<&str> = adj.keys().copied().collect();
        for n in keys {
            if !state.contains_key(n) {
                visit(n, &adj, &mut state, relations, path)?;
            }
        }
        Ok(())
    }

    fn triples(rels: &[Value]) -> Vec<(String, String, String)> {
        rels.iter()
            .map(|r| {
                (
                    s(r, "de").to_string(),
                    s(r, "para").to_string(),
                    s(r, "id").to_string(),
                )
            })
            .collect()
    }

    fn global_ids(data: &Value, path: &str) -> R {
        fn visit(v: &Value, c: &str, seen: &mut HashSet<String>) -> R {
            match v {
                Value::Object(o) => {
                    if let Some(id) = o.get("id").and_then(Value::as_str)
                        && !seen.insert(id.to_string())
                    {
                        return fail(
                            key(c, "id"),
                            format!("id duplicado no visual: {id}"),
                            "Ids de entidades e relações são únicos no visual",
                            DUPLICATE,
                        );
                    }
                    for (k, x) in o {
                        visit(x, &key(c, k), seen)?;
                    }
                }
                Value::Array(a) => {
                    for (i, x) in a.iter().enumerate() {
                        visit(x, &idx(c, i), seen)?;
                    }
                }
                _ => {}
            }
            Ok(())
        }
        visit(data, path, &mut HashSet::new())
    }

    type PatternCheck = fn(&Value, &str, &mut Ctx) -> R;

    fn quality(
        list_field: &'static str,
        label: &'static str,
    ) -> impl Fn(&Value, &str, &mut Ctx) -> R {
        move |x, c, ctx| {
            let items = arr(x, list_field);
            volume(items, &key(c, list_field), ctx, 12);
            repeated_labels(items, &key(c, list_field), Some(label), ctx);
            Ok(())
        }
    }

    fn anatomy(x: &Value, c: &str, _: &mut Ctx) -> R {
        let parts = arr(x, "partes");
        let valid = ids(parts);
        for (i, p) in parts.iter().enumerate() {
            if let Some(parent) = p.get("pai").and_then(Value::as_str)
                && !valid.contains(parent)
            {
                return fail(
                    key(&idx(&key(c, "partes"), i), "pai"),
                    format!("pai inexistente: {parent}"),
                    "Use o id de outra parte",
                    BAD_REFERENCE,
                );
            }
        }
        let rels: Vec<_> = parts
            .iter()
            .filter(|p| p.get("pai").is_some())
            .map(|p| {
                (
                    s(p, "pai").to_string(),
                    s(p, "id").to_string(),
                    s(p, "id").to_string(),
                )
            })
            .collect();
        acyclic(&rels, &key(c, "partes"))
    }

    fn state_machine(x: &Value, c: &str, _: &mut Ctx) -> R {
        let initial: Vec<usize> = arr(x, "estados")
            .iter()
            .enumerate()
            .filter(|(_, e)| e.get("inicial") == Some(&Value::Bool(true)))
            .map(|(i, _)| i)
            .collect();
        if initial.len() > 1 {
            return invalid(
                key(&idx(&key(c, "estados"), initial[1]), "inicial"),
                "mais de um estado inicial",
                "Marque no máximo um estado como inicial",
            );
        }
        refs(
            arr(x, "transicoes"),
            &key(c, "transicoes"),
            &ids(arr(x, "estados")),
            None,
            true,
        )
    }

    fn exploded(x: &Value, c: &str, _: &mut Ctx) -> R {
        let total: usize = arr(x, "camadas")
            .iter()
            .map(|l| arr(l, "partes").len())
            .sum();
        if total > 30 {
            return fail(
                key(c, "camadas"),
                format!("{total} partes no total; máximo 30"),
                "Divida em outro visual",
                LIMIT,
            );
        }
        Ok(())
    }

    fn sequence(x: &Value, c: &str, _: &mut Ctx) -> R {
        refs(
            arr(x, "mensagens"),
            &key(c, "mensagens"),
            &ids(arr(x, "participantes")),
            None,
            true,
        )
    }

    fn cause(x: &Value, c: &str, _: &mut Ctx) -> R {
        refs(
            arr(x, "ligacoes"),
            &key(c, "ligacoes"),
            &ids(arr(x, "fatores")),
            None,
            false,
        )?;
        acyclic(&triples(arr(x, "ligacoes")), &key(c, "ligacoes"))
    }

    fn before_after(x: &Value, c: &str, _: &mut Ctx) -> R {
        refs(
            arr(x, "mudancas"),
            &key(c, "mudancas"),
            &ids(arr(field(x, "antes"), "itens")),
            Some(&ids(arr(field(x, "depois"), "itens"))),
            true,
        )
    }

    fn decision_tree(x: &Value, c: &str, _: &mut Ctx) -> R {
        let nodes = arr(x, "nos");
        let valid = ids(nodes);
        let root = s(x, "raiz");
        if !valid.contains(root) {
            return fail(
                key(c, "raiz"),
                format!("raiz inexistente: {root}"),
                "Use o id de um nó da árvore",
                BAD_REFERENCE,
            );
        }
        let branches = arr(x, "ramos");
        refs(branches, &key(c, "ramos"), &valid, None, false)?;
        let mut parents: HashMap<&str, &str> = HashMap::new();
        let mut out: HashMap<&str, Vec<&Value>> = HashMap::new();
        for (i, r) in branches.iter().enumerate() {
            let (from, to) = (s(r, "de"), s(r, "para"));
            if to == root {
                return invalid(
                    idx(&key(c, "ramos"), i),
                    "ramo chegando na raiz",
                    "A raiz não tem pai",
                );
            }
            if parents.contains_key(to) {
                return invalid(
                    idx(&key(c, "ramos"), i),
                    format!("o nó {to} tem dois pais"),
                    "Numa árvore de decisão, cada nó tem um único pai",
                );
            }
            parents.insert(to, from);
            out.entry(from).or_default().push(r);
        }
        let mut reached: HashSet<&str> = HashSet::from([root]);
        let mut queue = vec![root];
        while let Some(n) = queue.pop() {
            for r in out.get(n).cloned().unwrap_or_default() {
                let to = s(r, "para");
                if reached.insert(to) {
                    queue.push(to);
                }
            }
        }
        for (i, n) in nodes.iter().enumerate() {
            let cn = idx(&key(c, "nos"), i);
            let id = s(n, "id");
            if !reached.contains(id) {
                return invalid(
                    &cn,
                    format!("nó {id} não é alcançado a partir da raiz"),
                    "Ligue-o à árvore ou remova-o",
                );
            }
            let k = out.get(id).map(Vec::len).unwrap_or(0);
            if s(n, "natureza") == "decisao" && k < 2 {
                return invalid(
                    &cn,
                    format!("decision {id} with {k} branch(es)"),
                    "Uma decisão precisa de pelo menos 2 ramos",
                );
            }
            if s(n, "natureza") == "resultado" && k > 0 {
                return invalid(
                    &cn,
                    format!("resultado {id} com saídas"),
                    "Resultados são folhas; use 'decisao' se houver ramos",
                );
            }
        }
        Ok(())
    }

    fn data_flow(x: &Value, c: &str, _: &mut Ctx) -> R {
        let kinds: HashSet<&str> = arr(x, "etapas").iter().map(|e| s(e, "natureza")).collect();
        if !(kinds.contains("origem") && kinds.contains("destino")) {
            return invalid(
                key(c, "etapas"),
                "fluxo sem origem ou sem destino",
                "Declare ao menos uma etapa 'origem' e uma 'destino'",
            );
        }
        refs(
            arr(x, "fluxos"),
            &key(c, "fluxos"),
            &ids(arr(x, "etapas")),
            None,
            true,
        )
    }

    fn annotated_code(x: &Value, c: &str, _: &mut Ctx) -> R {
        let n = s(x, "codigo").split('\n').count() as i64;
        for (i, a) in arr(x, "anotacoes").iter().enumerate() {
            let ca = idx(&key(c, "anotacoes"), i);
            let (start, end) = (
                a["inicio"].as_i64().unwrap_or(0),
                a["fim"].as_i64().unwrap_or(0),
            );
            if start > end {
                return invalid(
                    key(&ca, "fim"),
                    "fim antes do início",
                    "Use linhas inclusivas com inicio <= fim",
                );
            }
            if end > n {
                return invalid(
                    key(&ca, "fim"),
                    format!("linha {end} fora do trecho"),
                    &format!("O trecho tem {n} linhas (base 1, inclusivas)"),
                );
            }
        }
        Ok(())
    }

    fn series(value: Rule, max: usize) -> Rule {
        obj(
            vec![
                ("id", ident()),
                ("rotulo", txt(80)),
                ("valores", list(value, 1, max, false)),
            ],
            vec![("procedencia", provenance())],
        )
    }

    fn categories(min: usize, max: usize) -> Rule {
        list(line(80), min, max, false)
    }

    fn equal_series(x: &Value, c: &str, ctx: &mut Ctx) -> R {
        let n = arr(x, "categorias").len();
        for (i, serie) in arr(x, "series").iter().enumerate() {
            let k = arr(serie, "valores").len();
            if k != n {
                return invalid(
                    idx(&key(c, "series"), i),
                    format!("série com {k} valores para {n} categorias"),
                    "Cada série precisa de um valor por categoria, na mesma ordem",
                );
            }
        }
        repeated_labels(arr(x, "categorias"), &key(c, "categorias"), None, ctx);
        Ok(())
    }

    fn pie(x: &Value, c: &str, _: &mut Ctx) -> R {
        let total: f64 = arr(&arr(x, "series")[0], "valores")
            .iter()
            .filter_map(Value::as_f64)
            .sum();
        if total <= 0.0 {
            return invalid(
                idx(&key(c, "series"), 0),
                "as fatias somam zero",
                "Use ao menos um valor maior que zero",
            );
        }
        Ok(())
    }

    fn scatter(x: &Value, c: &str, ctx: &mut Ctx) -> R {
        volume(arr(x, "pontos"), &key(c, "pontos"), ctx, 30);
        Ok(())
    }

    fn chart(min_cats: usize, max_cats: usize, max_series: usize) -> Rule {
        obj(
            vec![
                ("categorias", categories(min_cats, max_cats)),
                (
                    "series",
                    list(series(number(-1e9, 1e9, ""), 24), 1, max_series, false),
                ),
            ],
            vec![("unidade", line(20))],
        )
    }

    fn pattern(name: &str) -> (Rule, Vec<Rule>) {
        let q = |f: &'static str| rule(quality(f, "rotulo"));
        let f = |p: PatternCheck| rule(p);
        match name {
            "anatomia" => (
                obj(
                    vec![(
                        "partes",
                        list(ent(vec![], vec![("pai", ident())]), 1, 30, false),
                    )],
                    vec![],
                ),
                vec![f(anatomy), q("partes")],
            ),
            "matriz" => (
                obj(
                    vec![
                        ("eixos", obj(vec![("x", axis()), ("y", axis())], vec![])),
                        (
                            "itens",
                            list(ent(vec![("x", pos()), ("y", pos())], vec![]), 1, 24, false),
                        ),
                    ],
                    vec![],
                ),
                vec![q("itens")],
            ),
            "maquina-estados" => (
                obj(
                    vec![
                        (
                            "estados",
                            list(ent(vec![], vec![("inicial", boolean())]), 1, 24, false),
                        ),
                        (
                            "transicoes",
                            list(
                                rel(vec![("rotulo", txt(200))], vec![("condicao", txt(300))]),
                                0,
                                48,
                                false,
                            ),
                        ),
                    ],
                    vec![],
                ),
                vec![f(state_machine), q("estados")],
            ),
            "vista-explodida" => (
                obj(
                    vec![(
                        "camadas",
                        list(
                            ent(
                                vec![("partes", list(ent(vec![], vec![]), 0, 30, false))],
                                vec![],
                            ),
                            2,
                            12,
                            false,
                        ),
                    )],
                    vec![],
                ),
                vec![f(exploded)],
            ),
            "sequencia" => (
                obj(
                    vec![
                        ("participantes", list(ent(vec![], vec![]), 2, 12, false)),
                        (
                            "mensagens",
                            list(
                                rel(
                                    vec![("rotulo", txt(200))],
                                    vec![("natureza", one_of(&["pedido", "resposta", "evento"]))],
                                ),
                                1,
                                48,
                                false,
                            ),
                        ),
                    ],
                    vec![],
                ),
                vec![f(sequence)],
            ),
            "causa-efeito" => (
                obj(
                    vec![
                        (
                            "fatores",
                            list(
                                ent(vec![("natureza", one_of(&["causa", "efeito"]))], vec![]),
                                2,
                                30,
                                false,
                            ),
                        ),
                        ("ligacoes", list(rel(vec![], vec![]), 1, 48, false)),
                    ],
                    vec![],
                ),
                vec![f(cause), q("fatores")],
            ),
            "espectro" => (
                obj(
                    vec![
                        ("eixo", axis()),
                        (
                            "itens",
                            list(ent(vec![("posicao", pos())], vec![]), 1, 24, false),
                        ),
                    ],
                    vec![],
                ),
                vec![q("itens")],
            ),
            "antes-depois" => {
                let side = || {
                    obj(
                        vec![
                            ("id", ident()),
                            ("rotulo", txt(120)),
                            ("itens", list(ent(vec![], vec![]), 1, 20, false)),
                        ],
                        vec![],
                    )
                };
                (
                    obj(
                        vec![
                            ("antes", side()),
                            ("depois", side()),
                            ("mudancas", list(rel(vec![], vec![]), 0, 30, false)),
                        ],
                        vec![],
                    ),
                    vec![f(before_after)],
                )
            }
            "arvore-decisao" => (
                obj(
                    vec![
                        ("raiz", ident()),
                        (
                            "nos",
                            list(
                                ent(
                                    vec![("natureza", one_of(&["decisao", "resultado"]))],
                                    vec![],
                                ),
                                1,
                                30,
                                false,
                            ),
                        ),
                        (
                            "ramos",
                            list(rel(vec![("rotulo", txt(200))], vec![]), 0, 48, false),
                        ),
                    ],
                    vec![],
                ),
                vec![f(decision_tree)],
            ),
            "fluxo-dados" => (
                obj(
                    vec![
                        (
                            "etapas",
                            list(
                                ent(
                                    vec![(
                                        "natureza",
                                        one_of(&["origem", "transformacao", "destino"]),
                                    )],
                                    vec![],
                                ),
                                2,
                                30,
                                false,
                            ),
                        ),
                        (
                            "fluxos",
                            list(rel(vec![("rotulo", txt(200))], vec![]), 1, 48, false),
                        ),
                    ],
                    vec![],
                ),
                vec![f(data_flow), q("etapas")],
            ),
            "codigo-anotado" => (
                obj(
                    vec![
                        ("codigo", txt(20000)),
                        (
                            "anotacoes",
                            list(
                                obj(
                                    vec![
                                        ("id", ident()),
                                        ("inicio", integer(1, 100000)),
                                        ("fim", integer(1, 100000)),
                                        ("texto", txt(1000)),
                                    ],
                                    vec![("detalhes", txt(2000)), ("procedencia", provenance())],
                                ),
                                1,
                                30,
                                false,
                            ),
                        ),
                    ],
                    vec![("linguagem", line(40)), ("arquivo", line(300))],
                ),
                vec![f(annotated_code)],
            ),
            "linha-tempo" => (
                obj(
                    vec![(
                        "eventos",
                        list(ent(vec![("quando", txt(80))], vec![]), 1, 40, false),
                    )],
                    vec![],
                ),
                vec![q("eventos")],
            ),
            "barras" => (
                chart(1, 12, 4),
                vec![f(equal_series), rule(quality("series", "rotulo"))],
            ),
            "linhas" | "area" => (
                chart(2, 24, 6),
                vec![f(equal_series), rule(quality("series", "rotulo"))],
            ),
            "pizza" => (
                obj(
                    vec![
                        ("categorias", categories(1, 8)),
                        ("series", list(series(number(0.0, 1e9, ""), 8), 1, 1, false)),
                    ],
                    vec![("unidade", line(20))],
                ),
                vec![f(equal_series), f(pie)],
            ),
            "dispersao" => (
                obj(
                    vec![(
                        "pontos",
                        list(
                            ent(
                                vec![
                                    ("x", number(-1e12, 1e12, "")),
                                    ("y", number(-1e12, 1e12, "")),
                                ],
                                vec![],
                            ),
                            1,
                            60,
                            false,
                        ),
                    )],
                    vec![("eixoX", line(80)), ("eixoY", line(80))],
                ),
                vec![f(scatter)],
            ),
            _ => (
                obj(
                    vec![("valores", list(number(-1e12, 1e12, ""), 1, 200, false))],
                    vec![
                        ("bins", integer(1, 20)),
                        ("unidade", line(20)),
                        ("procedencia", provenance()),
                    ],
                ),
                vec![],
            ),
        }
    }

    fn measurements(b: &Value, c: &str, ctx: &mut Ctx) -> R {
        obj(
            vec![("metrica", line(60))],
            vec![
                ("alvos", list(node_id(), 1, 24, false)),
                ("tarefa", line(80)),
                ("ambiente", list(line(40), 1, 8, false)),
                ("desde", line(40)),
                ("ate", line(40)),
                ("agrupar", one_of(&["alvo", "data"])),
            ],
        )(field(b, "medicoes"), &key(c, "medicoes"), ctx)?;
        let metric = s(field(b, "medicoes"), "metrica");
        if let Some(known) = &ctx.o.metrics
            && !known.contains(metric)
        {
            let mut all: Vec<_> = known.iter().cloned().collect();
            all.sort();
            let shown = if all.is_empty() {
                "nenhuma".to_string()
            } else {
                all.join(", ")
            };
            return fail(
                key(c, "medicoes.metrica"),
                format!("métrica desconhecida: '{metric}'"),
                &format!("Declare-a no catálogo (kg metricas adicionar) ou use uma de: {shown}"),
                "DSL_METRICA_INEXISTENTE",
            );
        }
        Ok(())
    }

    pub fn verify(b: &Value, c: &str, ctx: &mut Ctx) -> R {
        let name = s(b, "padrao");
        if b.get("dados").is_some() && b.get("medicoes").is_some() {
            return invalid(
                c,
                "use 'dados' ou 'medicoes', não os dois",
                "Apague um dos campos: números digitados ou consulta",
            );
        }
        if b.get("medicoes").is_some() {
            if !["barras", "linhas", "area"].contains(&name) {
                return invalid(
                    c,
                    format!("padrão '{name}' não aceita 'medicoes' (use barras, linhas ou area)"),
                    "Mude o 'padrao' ou use 'dados' com os valores digitados",
                );
            }
            return measurements(b, c, ctx);
        }
        let Some(data) = b.get("dados") else {
            return invalid(
                c,
                "bloco visual sem 'dados' nem 'medicoes'",
                "Declare os números em 'dados' ou a consulta em 'medicoes'",
            );
        };
        let (schema, checks) = pattern(name);
        let dc = key(c, "dados");
        schema(data, &dc, ctx)?;
        global_ids(data, &dc)?;
        for check in checks {
            check(data, &dc, ctx)?;
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ diagram

mod diagram {
    use super::*;

    pub fn edge_id(a: &Value) -> String {
        match a.get("id").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => id.to_string(),
            _ => format!("{}->{}", s(a, "de"), s(a, "para")),
        }
    }

    pub fn required() -> Fields {
        vec![(
            "nos",
            list(
                obj(
                    vec![("id", ident()), ("rotulo", txt(160))],
                    vec![
                        ("natureza", line(40)),
                        ("grupo", line(60)),
                        ("importancia", one_of(&["primaria", "secundaria", "apoio"])),
                        ("no", node_id()),
                        ("detalhes", txt(1000)),
                        ("procedencia", one_of(&PROVENANCES)),
                    ],
                ),
                1,
                60,
                false,
            ),
        )]
    }

    pub fn optional() -> Fields {
        vec![
            (
                "arestas",
                list(
                    obj(
                        vec![("de", ident()), ("para", ident())],
                        vec![
                            ("id", ident()),
                            ("rotulo", txt(160)),
                            ("detalhes", txt(1000)),
                            ("procedencia", one_of(&PROVENANCES)),
                        ],
                    ),
                    0,
                    120,
                    false,
                ),
            ),
            ("direcao", one_of(&["LR", "TB"])),
            ("distribuicao", one_of(&["camadas", "grupos"])),
        ]
    }

    pub fn verify(b: &Value, c: &str, ctx: &mut Ctx) -> R {
        let nodes = arr(b, "nos");
        unique_ids(nodes, &key(c, "nos"), "id", "id de nó")?;
        let valid = visual::ids(nodes);
        let mut seen = HashSet::new();
        for (i, a) in arr(b, "arestas").iter().enumerate() {
            let ca = idx(&key(c, "arestas"), i);
            for f in ["de", "para"] {
                if !valid.contains(s(a, f)) {
                    return fail(
                        key(&ca, f),
                        format!("nó inexistente no diagrama: {}", s(a, f)),
                        "Use o id de um nó deste diagrama",
                        BAD_REFERENCE,
                    );
                }
            }
            let k = edge_id(a);
            if valid.contains(&k) || !seen.insert(k.clone()) {
                return fail(
                    &ca,
                    format!("aresta repetida: {k}"),
                    "Dê um 'id' próprio a arestas com a mesma origem e destino",
                    DUPLICATE,
                );
            }
        }
        volume(nodes, &key(c, "nos"), ctx, 24);
        repeated_labels(nodes, &key(c, "nos"), Some("rotulo"), ctx);
        Ok(())
    }
}

// ------------------------------------------------------------------ script (roteiro)

mod script {
    use super::*;

    const STATES: &[&str] = &["ocioso", "ativo", "sucesso", "atencao", "erro", "concluido"];
    const OPS: &[&str] = &[
        "revelar",
        "ocultar",
        "enquadrar",
        "enquadrar-tudo",
        "comentar",
        "remover-comentario",
        "focar",
        "transferir",
        "transformar",
        "ramificar",
        "explicar",
    ];

    fn target(v: &Value, c: &str, ctx: &mut Ctx) -> R {
        obj(
            vec![("bloco", ident())],
            vec![("no", ident()), ("aresta", line(140))],
        )(v, c, ctx)?;
        if v.get("no").is_some() == v.get("aresta").is_some() {
            return invalid(
                c,
                "alvo precisa de 'no' ou de 'aresta' (um dos dois)",
                r#"E.g. {"bloco":"fluxo","no":"api"}"#,
            );
        }
        Ok(())
    }

    fn node_target(v: &Value, c: &str, ctx: &mut Ctx) -> R {
        target(v, c, ctx)?;
        if v.get("no").is_none() {
            return invalid(
                c,
                "este alvo precisa ser um nó",
                r#"Use {"bloco":...,"no":...}"#,
            );
        }
        Ok(())
    }

    fn duration() -> Rule {
        integer(0, 5000)
    }

    fn transition() -> Fields {
        vec![
            ("transicao", one_of(&["fade", "instantanea"])),
            ("duracao_ms", duration()),
        ]
    }

    fn with_transition() -> Option<Rule> {
        Some(rule(|v, c, _| {
            if v.get("duracao_ms").is_some() && s(v, "transicao") != "fade" {
                return invalid(
                    key(c, "duracao_ms"),
                    r#"duracao_ms sem transicao "fade""#,
                    r#"Declare "transicao": "fade" ou remova duracao_ms (sem fade a mudança é instantânea)"#,
                );
            }
            Ok(())
        }))
    }

    fn op_kind(name: &'static str) -> Rule {
        rule(move |v, c, _| {
            if v.as_str() == Some(name) {
                Ok(())
            } else {
                invalid(
                    c,
                    format!("valor inválido: {}", repr(v)),
                    &format!("Use: {name}"),
                )
            }
        })
    }

    fn operation_rule(op: &'static str) -> Rule {
        let t = || rule(target);
        match op {
            "revelar" | "ocultar" => object(
                vec![("op", op_kind(op)), ("alvo", t())],
                transition(),
                with_transition(),
            ),
            "enquadrar" => obj(
                vec![("op", op_kind(op)), ("alvos", list(t(), 1, 24, false))],
                vec![("duracao_ms", duration())],
            ),
            "enquadrar-tudo" => obj(
                vec![("op", op_kind(op)), ("bloco", ident())],
                vec![("duracao_ms", duration())],
            ),
            "comentar" => object(
                vec![
                    ("op", op_kind(op)),
                    ("id", ident()),
                    ("alvo", t()),
                    ("texto", txt(300)),
                ],
                transition(),
                with_transition(),
            ),
            "remover-comentario" => object(
                vec![("op", op_kind(op)), ("id", ident())],
                transition(),
                with_transition(),
            ),
            "focar" => obj(vec![("op", op_kind(op)), ("alvo", t())], vec![]),
            "transferir" => obj(
                vec![
                    ("op", op_kind(op)),
                    ("de", rule(node_target)),
                    ("para", rule(node_target)),
                ],
                vec![("rotulo", txt(120))],
            ),
            "transformar" => obj(
                vec![
                    ("op", op_kind(op)),
                    ("alvo", t()),
                    ("estado", one_of(STATES)),
                ],
                vec![],
            ),
            "ramificar" => obj(
                vec![
                    ("op", op_kind(op)),
                    (
                        "opcoes",
                        list(
                            obj(vec![("rotulo", txt(80)), ("passo", ident())], vec![]),
                            2,
                            6,
                            false,
                        ),
                    ),
                ],
                vec![],
            ),
            _ => obj(
                vec![("op", op_kind(op)), ("texto", txt(1000))],
                vec![("procedencia", one_of(&PROVENANCES))],
            ),
        }
    }

    fn operation(v: &Value, c: &str, ctx: &mut Ctx) -> R {
        let op = v
            .get("op")
            .and_then(Value::as_str)
            .and_then(|o| OPS.iter().find(|x| **x == o).copied());
        let Some(op) = op.filter(|_| v.is_object()) else {
            let shown = if v.is_object() {
                v.get("op").map(repr).unwrap_or_else(|| "None".into())
            } else {
                repr(v)
            };
            return invalid(
                key(c, "op"),
                format!("operação desconhecida: {shown}"),
                &format!("Use: {}", OPS.join(", ")),
            );
        };
        operation_rule(op)(v, c, ctx)
    }

    pub fn rule_top() -> Rule {
        let step = obj(
            vec![
                ("id", ident()),
                ("explicacao", txt(1000)),
                ("operacoes", list(rule(operation), 0, 20, false)),
            ],
            vec![],
        );
        let scene = obj(
            vec![("id", ident()), ("passos", list(step, 1, 40, false))],
            vec![("titulo", txt(200))],
        );
        obj(vec![("cenas", list(scene, 1, 12, false))], vec![])
    }

    pub fn verify(doc: &Map<String, Value>, ctx: &mut Ctx) -> R {
        let Some(script) = doc.get("roteiro") else {
            return Ok(());
        };
        let scenes = arr(script, "cenas");
        unique_ids(scenes, "roteiro.cenas", "id", "id de cena")?;
        let mut steps: HashMap<String, String> = HashMap::new();
        for (i, scene) in scenes.iter().enumerate() {
            for (j, p) in arr(scene, "passos").iter().enumerate() {
                let cp = format!("roteiro.cenas[{i}].passos[{j}]");
                let id = s(p, "id").to_string();
                if steps.contains_key(&id) {
                    return fail(
                        key(&cp, "id"),
                        format!("id de passo duplicado: {id}"),
                        "Ids de passos são únicos no roteiro",
                        DUPLICATE,
                    );
                }
                steps.insert(id, cp);
            }
        }
        let blocks = ctx.blocks.clone();
        let diagram = |bid: &str, c: &str| -> Result<Value, KgError> {
            match blocks.get(bid) {
                Some(b) if s(b, "tipo") == "diagrama" => Ok(b.clone()),
                _ => Err(KgError::new(
                    BAD_REFERENCE,
                    format!("bloco inexistente ou que não é diagrama: {bid}"),
                )
                .at(c)
                .hint("O roteiro atua sobre blocos 'diagrama' do documento")),
            }
        };
        let check = |t: &Value, c: &str| -> R {
            let bid = s(t, "bloco");
            let b = diagram(bid, &key(c, "bloco"))?;
            if let Some(n) = t.get("no").and_then(Value::as_str)
                && !visual::ids(arr(&b, "nos")).contains(n)
            {
                let all: Vec<&str> = arr(&b, "nos").iter().map(|x| s(x, "id")).collect();
                return fail(
                    key(c, "no"),
                    format!("nó inexistente no diagrama {bid}: {n}"),
                    &format!("Nós do diagrama: {}", all.join(", ")),
                    BAD_REFERENCE,
                );
            }
            if let Some(e) = t.get("aresta").and_then(Value::as_str)
                && !arr(&b, "arestas").iter().any(|a| diagram::edge_id(a) == e)
            {
                return fail(
                    key(c, "aresta"),
                    format!("aresta inexistente no diagrama {bid}: {e}"),
                    "Use o 'id' da aresta ou 'de->para'",
                    BAD_REFERENCE,
                );
            }
            Ok(())
        };
        let mut comments: HashMap<String, (usize, String)> = HashMap::new();
        for (i, scene) in scenes.iter().enumerate() {
            for (j, p) in arr(scene, "passos").iter().enumerate() {
                for (k, op) in arr(p, "operacoes").iter().enumerate() {
                    if s(op, "op") == "comentar" {
                        let co = format!("roteiro.cenas[{i}].passos[{j}].operacoes[{k}]");
                        let id = s(op, "id").to_string();
                        if let Some((_, prev)) = comments.get(&id) {
                            return fail(
                                key(&co, "id"),
                                format!("id de comentário duplicado: {id} (já usado em {prev})"),
                                "Ids de comentários são únicos no roteiro",
                                DUPLICATE,
                            );
                        }
                        comments.insert(id, (i, co));
                    }
                }
            }
        }
        for (i, scene) in scenes.iter().enumerate() {
            for (j, p) in arr(scene, "passos").iter().enumerate() {
                for (k, op) in arr(p, "operacoes").iter().enumerate() {
                    let co = format!("roteiro.cenas[{i}].passos[{j}].operacoes[{k}]");
                    for f in ["alvo", "de", "para"] {
                        if let Some(t) = op.get(f) {
                            check(t, &key(&co, f))?;
                        }
                    }
                    let kind = s(op, "op");
                    if kind == "enquadrar" {
                        let targets = arr(op, "alvos");
                        let first = s(&targets[0], "bloco");
                        for (m, t) in targets.iter().enumerate() {
                            let ct = idx(&key(&co, "alvos"), m);
                            check(t, &ct)?;
                            if s(t, "bloco") != first {
                                return fail(
                                    key(&ct, "bloco"),
                                    format!(
                                        "alvo de outro diagrama: {} (o primeiro é {first})",
                                        s(t, "bloco")
                                    ),
                                    "Um enquadramento aproxima elementos de um único diagrama",
                                    BAD_REFERENCE,
                                );
                            }
                        }
                    }
                    if kind == "enquadrar-tudo" {
                        diagram(s(op, "bloco"), &key(&co, "bloco"))?;
                    }
                    if kind == "remover-comentario"
                        && comments.get(s(op, "id")).map(|(scene_i, _)| *scene_i) != Some(i)
                    {
                        let mut declared: Vec<&String> = comments
                            .iter()
                            .filter(|(_, (ci, _))| *ci == i)
                            .map(|(id, _)| id)
                            .collect();
                        declared.sort();
                        let shown = if declared.is_empty() {
                            "(nenhum)".to_string()
                        } else {
                            declared
                                .iter()
                                .map(|x| x.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        };
                        return fail(
                            key(&co, "id"),
                            format!("comentário não declarado nesta cena: {}", s(op, "id")),
                            &format!("Comentários da cena: {shown}"),
                            BAD_REFERENCE,
                        );
                    }
                    for (m, o) in arr(op, "opcoes").iter().enumerate() {
                        if !steps.contains_key(s(o, "passo")) {
                            return fail(
                                key(&idx(&key(&co, "opcoes"), m), "passo"),
                                format!("passo inexistente: {}", s(o, "passo")),
                                "Aponte para o id de um passo do roteiro",
                                BAD_REFERENCE,
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ deep documentation (index + pages)

pub mod deep {
    use super::*;

    pub const STAGES: &[&str] = &[
        "descoberta",
        "pesquisa",
        "modelagem",
        "narrativa",
        "visual",
        "composicao",
        "revisao",
    ];
    pub const NATURES: &[&str] = &["observada", "inferida", "incerta", "hipotetica"];
    pub const CHECKS: &[&str] = &["estrutural", "tecnica", "editorial", "navegador"];

    /// State of a deep index given every canvas of the project (port of `estado_efetivo`): `None` for a
    /// page; `rascunho` until reviewed; `revisao-desatualizada` when the index or any reviewed page
    /// moved on or went stale; `revisado` otherwise.
    pub fn effective_state(doc: &Value, all: &[Value]) -> Option<&'static str> {
        let dd = doc.get("documentacao")?;
        if dd.get("papel").and_then(Value::as_str) != Some("indice") {
            return None;
        }
        let registry = dd.get("registro").and_then(Value::as_object);
        let Some(registry) = registry.filter(|r| !r.is_empty()) else {
            return Some("rascunho");
        };
        if dd.get("estado").and_then(Value::as_str) != Some("revisado") {
            return Some("rascunho");
        }
        let stale = |c: &Value| c.get("estado").and_then(Value::as_str) == Some("desatualizado");
        if registry.get("revisaoIndice") != doc.get("revisao") || stale(doc) {
            return Some("revisao-desatualizada");
        }
        let reviewed = registry
            .get("paginas")
            .and_then(Value::as_object)
            .into_iter()
            .flatten();
        for (id, revision) in reviewed {
            let page = all
                .iter()
                .find(|c| c.get("id").and_then(Value::as_str) == Some(id));
            if page.is_none_or(|p| p.get("revisao") != Some(revision) || stale(p)) {
                return Some("revisao-desatualizada");
            }
        }
        Some("revisado")
    }

    fn canvas_ref() -> Rule {
        let base = line(80);
        rule(move |v, c, ctx| {
            base(v, c, ctx)?;
            if !is_canvas_id(s_val(v)) {
                return invalid(
                    c,
                    format!("id de canvas inválido: {}", repr(v)),
                    "Use o id kebab-case do canvas da página",
                );
            }
            Ok(())
        })
    }

    fn s_val(v: &Value) -> &str {
        v.as_str().unwrap_or_default()
    }

    fn target() -> Rule {
        obj(
            vec![],
            vec![
                ("pagina", ident()),
                ("indice", boolean()),
                ("secao", ident()),
                ("bloco", ident()),
            ],
        )
    }

    fn ids(max: usize) -> Rule {
        list(ident(), 0, max, true)
    }

    fn index_schema() -> Rule {
        obj(
            vec![
                ("versao", integer(1, 1)),
                ("papel", one_of(&["indice"])),
                ("estado", one_of(&["rascunho", "revisado"])),
                (
                    "pedido",
                    obj(
                        vec![
                            ("resumo", txt(1000)),
                            (
                                "perguntas",
                                list(
                                    obj(vec![("id", ident()), ("texto", txt(300))], vec![]),
                                    1,
                                    24,
                                    false,
                                ),
                            ),
                        ],
                        vec![
                            ("publico", txt(300)),
                            ("escopo", txt(600)),
                            ("restricoes", list(txt(300), 0, 24, false)),
                        ],
                    ),
                ),
                (
                    "etapas",
                    list(
                        obj(
                            vec![
                                ("id", one_of(STAGES)),
                                ("estado", one_of(&["pendente", "concluida", "bloqueada"])),
                            ],
                            vec![
                                ("resumo", txt(1000)),
                                ("lacunas", list(txt(300), 0, 24, false)),
                            ],
                        ),
                        7,
                        7,
                        false,
                    ),
                ),
                (
                    "capitulos",
                    list(
                        obj(
                            vec![("id", ident()), ("titulo", txt(200))],
                            vec![("objetivo", txt(600))],
                        ),
                        1,
                        24,
                        false,
                    ),
                ),
                (
                    "paginas",
                    list(
                        obj(
                            vec![
                                ("id", ident()),
                                ("canvas", canvas_ref()),
                                ("capitulo", ident()),
                                ("nivel", integer(1, 3)),
                                ("titulo", txt(200)),
                            ],
                            vec![("objetivo", txt(600))],
                        ),
                        0,
                        64,
                        false,
                    ),
                ),
            ],
            vec![
                (
                    "fontes",
                    list(
                        obj(
                            vec![("id", ident()), ("fonte", noop()), ("examinada", boolean())],
                            vec![],
                        ),
                        0,
                        256,
                        false,
                    ),
                ),
                (
                    "alegacoes",
                    list(
                        obj(
                            vec![
                                ("id", ident()),
                                ("texto", txt(1000)),
                                ("natureza", one_of(NATURES)),
                            ],
                            vec![
                                ("fontes", ids(64)),
                                ("base", ids(64)),
                                ("nos", list(node_id(), 0, 32, true)),
                                ("justificativa", txt(1000)),
                                ("lacuna", txt(600)),
                                ("destinos", list(target(), 0, 32, false)),
                            ],
                        ),
                        0,
                        512,
                        false,
                    ),
                ),
                (
                    "conceitos",
                    list(
                        obj(
                            vec![("id", ident()), ("rotulo", txt(200))],
                            vec![
                                ("alegacoes", ids(64)),
                                ("prerequisitos", ids(64)),
                                ("destinos", list(target(), 0, 32, false)),
                            ],
                        ),
                        0,
                        256,
                        false,
                    ),
                ),
                (
                    "ligacoes",
                    list(
                        obj(
                            vec![
                                ("id", ident()),
                                ("de", target()),
                                ("para", target()),
                                (
                                    "tipo",
                                    one_of(&[
                                        "aprofundar",
                                        "resumir",
                                        "relacionado",
                                        "prerequisito",
                                    ]),
                                ),
                            ],
                            vec![],
                        ),
                        0,
                        512,
                        false,
                    ),
                ),
                (
                    "cobertura",
                    list(
                        obj(
                            vec![
                                ("pergunta", ident()),
                                ("destinos", list(target(), 0, 32, false)),
                            ],
                            vec![("lacuna", txt(600))],
                        ),
                        0,
                        24,
                        false,
                    ),
                ),
                (
                    "revisao",
                    obj(
                        vec![],
                        vec![
                            (
                                "verificacoes",
                                list(
                                    obj(
                                        vec![
                                            ("tipo", one_of(CHECKS)),
                                            (
                                                "estado",
                                                one_of(&["aprovada", "reprovada", "nao-executada"]),
                                            ),
                                        ],
                                        vec![("por", txt(80)), ("resumo", txt(1000))],
                                    ),
                                    0,
                                    4,
                                    false,
                                ),
                            ),
                            (
                                "achados",
                                list(
                                    obj(
                                        vec![
                                            ("id", ident()),
                                            ("severidade", one_of(&["bloqueante", "aviso"])),
                                            ("motivo", txt(1000)),
                                            ("estado", one_of(&["aberto", "resolvido"])),
                                        ],
                                        vec![("alvo", target()), ("resolucao", txt(1000))],
                                    ),
                                    0,
                                    128,
                                    false,
                                ),
                            ),
                        ],
                    ),
                ),
                ("registro", noop()), // set by the kg on review; the sent value is ignored
            ],
        )
    }

    fn page_schema() -> Rule {
        obj(
            vec![
                ("versao", integer(1, 1)),
                ("papel", one_of(&["pagina"])),
                ("indice", canvas_ref()),
                ("pagina", ident()),
                ("nivel", integer(1, 3)),
            ],
            vec![],
        )
    }

    fn check_target(a: &Value, c: &str, pages: &HashSet<&str>) -> R {
        let has_page = a.get("pagina").is_some();
        let is_index = a.get("indice") == Some(&Value::Bool(true));
        if has_page == is_index {
            return invalid(
                c,
                "destino precisa de 'pagina' ou de 'indice': true (um dos dois)",
                r#"E.g. {"pagina":"n2","secao":"fluxo"}"#,
            );
        }
        if has_page && !pages.contains(s(a, "pagina")) {
            return fail(
                key(c, "pagina"),
                format!("página inexistente no plano: {}", s(a, "pagina")),
                "Use o id de uma página de 'paginas'",
                BAD_REFERENCE,
            );
        }
        Ok(())
    }

    fn check_refs(list: &[Value], c: &str, valid: &HashSet<&str>, label: &str) -> R {
        for (i, x) in list.iter().enumerate() {
            let v = x.as_str().unwrap_or_default();
            if !valid.contains(v) {
                return fail(
                    idx(c, i),
                    format!("{label} inexistente: {v}"),
                    &format!("Declare o {label} antes de citá-lo"),
                    BAD_REFERENCE,
                );
            }
        }
        Ok(())
    }

    fn index(v: &Value, c: &str, ctx: &mut Ctx) -> R {
        index_schema()(v, c, ctx)?;
        for f in [
            "capitulos",
            "paginas",
            "fontes",
            "alegacoes",
            "conceitos",
            "ligacoes",
        ] {
            unique_ids(arr(v, f), &key(c, f), "id", &format!("id in {f}"))?;
        }
        unique_ids(
            arr(field(v, "pedido"), "perguntas"),
            &key(&key(c, "pedido"), "perguntas"),
            "id",
            "id de pergunta",
        )?;
        unique_ids(
            arr(v, "paginas"),
            &key(c, "paginas"),
            "canvas",
            "canvas de página",
        )?;
        let mut stages: Vec<&str> = arr(v, "etapas").iter().map(|e| s(e, "id")).collect();
        stages.sort();
        let mut all = STAGES.to_vec();
        all.sort();
        if stages != all {
            return invalid(
                key(c, "etapas"),
                "as etapas precisam ser as 7, uma de cada",
                &format!("Stages: {}", STAGES.join(", ")),
            );
        }
        let chapters: HashSet<&str> = arr(v, "capitulos").iter().map(|x| s(x, "id")).collect();
        let pages: HashSet<&str> = arr(v, "paginas").iter().map(|x| s(x, "id")).collect();
        let sources: HashMap<&str, &Value> =
            arr(v, "fontes").iter().map(|f| (s(f, "id"), f)).collect();
        let claims: HashSet<&str> = arr(v, "alegacoes").iter().map(|x| s(x, "id")).collect();
        let concepts: HashSet<&str> = arr(v, "conceitos").iter().map(|x| s(x, "id")).collect();
        let questions: HashSet<&str> = arr(field(v, "pedido"), "perguntas")
            .iter()
            .map(|x| s(x, "id"))
            .collect();
        for (i, p) in arr(v, "paginas").iter().enumerate() {
            if !chapters.contains(s(p, "capitulo")) {
                return fail(
                    key(&idx(&key(c, "paginas"), i), "capitulo"),
                    format!("capítulo inexistente: {}", s(p, "capitulo")),
                    "Use o id de um capítulo",
                    BAD_REFERENCE,
                );
            }
        }
        let source_set: HashSet<&str> = sources.keys().copied().collect();
        for (i, a) in arr(v, "alegacoes").iter().enumerate() {
            let ca = idx(&key(c, "alegacoes"), i);
            check_refs(arr(a, "fontes"), &key(&ca, "fontes"), &source_set, "source")?;
            let others: HashSet<&str> = claims
                .iter()
                .copied()
                .filter(|x| *x != s(a, "id"))
                .collect();
            check_refs(arr(a, "base"), &key(&ca, "base"), &others, "claim")?;
            for (k, t) in arr(a, "destinos").iter().enumerate() {
                check_target(t, &idx(&key(&ca, "destinos"), k), &pages)?;
            }
            let id = s(a, "id");
            match s(a, "natureza") {
                "observada" => {
                    let examined = arr(a, "fontes").iter().any(|f| {
                        sources
                            .get(f.as_str().unwrap_or_default())
                            .is_some_and(|x| x.get("examinada") == Some(&Value::Bool(true)))
                    });
                    if !(examined || !arr(a, "nos").is_empty()) {
                        return invalid(
                            &ca,
                            format!("alegação observada sem evidência: {id}"),
                            "Cite uma fonte examinada ou um nó do grafo, ou rebaixe para 'inferida' ou 'incerta'",
                        );
                    }
                }
                "inferida" if arr(a, "base").is_empty() && a.get("justificativa").is_none() => {
                    return invalid(
                        &ca,
                        format!("inferência sem base: {id}"),
                        "Informe 'base' (outras alegações) ou 'justificativa'",
                    );
                }
                n @ ("incerta" | "hipotetica")
                    if a.get("lacuna").is_none() && a.get("justificativa").is_none() =>
                {
                    return invalid(
                        &ca,
                        format!("alegação {n} sem lacuna: {id}"),
                        "Diga o que falta saber em 'lacuna' ou explique em 'justificativa'",
                    );
                }
                _ => {}
            }
        }
        for (i, x) in arr(v, "conceitos").iter().enumerate() {
            let cx = idx(&key(c, "conceitos"), i);
            check_refs(
                arr(x, "alegacoes"),
                &key(&cx, "alegacoes"),
                &claims,
                "claim",
            )?;
            let others: HashSet<&str> = concepts
                .iter()
                .copied()
                .filter(|y| *y != s(x, "id"))
                .collect();
            check_refs(
                arr(x, "prerequisitos"),
                &key(&cx, "prerequisitos"),
                &others,
                "concept",
            )?;
            for (k, t) in arr(x, "destinos").iter().enumerate() {
                check_target(t, &idx(&key(&cx, "destinos"), k), &pages)?;
            }
        }
        for (i, l) in arr(v, "ligacoes").iter().enumerate() {
            check_target(
                field(l, "de"),
                &key(&idx(&key(c, "ligacoes"), i), "de"),
                &pages,
            )?;
            check_target(
                field(l, "para"),
                &key(&idx(&key(c, "ligacoes"), i), "para"),
                &pages,
            )?;
        }
        for (i, cov) in arr(v, "cobertura").iter().enumerate() {
            let cc = idx(&key(c, "cobertura"), i);
            if !questions.contains(s(cov, "pergunta")) {
                return fail(
                    key(&cc, "pergunta"),
                    format!("pergunta inexistente: {}", s(cov, "pergunta")),
                    "Use o id de uma pergunta do pedido",
                    BAD_REFERENCE,
                );
            }
            for (k, t) in arr(cov, "destinos").iter().enumerate() {
                check_target(t, &idx(&key(&cc, "destinos"), k), &pages)?;
            }
        }
        let review = field(v, "revisao");
        for (i, a) in arr(review, "achados").iter().enumerate() {
            if let Some(t) = a.get("alvo") {
                check_target(
                    t,
                    &key(&idx(&key(&key(c, "revisao"), "achados"), i), "alvo"),
                    &pages,
                )?;
            }
        }
        let kinds: Vec<&str> = arr(review, "verificacoes")
            .iter()
            .map(|x| s(x, "tipo"))
            .collect();
        if kinds.iter().collect::<HashSet<_>>().len() != kinds.len() {
            return fail(
                key(&key(c, "revisao"), "verificacoes"),
                "verificação repetida",
                "Uma entrada por tipo de verificação",
                DUPLICATE,
            );
        }
        Ok(())
    }

    pub fn documentation(v: &Value, c: &str, ctx: &mut Ctx) -> R {
        match v.get("papel").and_then(Value::as_str) {
            Some("indice") if v.is_object() => index(v, c, ctx),
            Some("pagina") if v.is_object() => page_schema()(v, c, ctx),
            _ => invalid(
                key(c, "papel"),
                "papel inválido",
                "Use 'indice' ou 'pagina'",
            ),
        }
    }
}

// ------------------------------------------------------------------ Change canvas (norma)

mod norm {
    use super::*;

    pub const VIEWS: &[&str] = &[
        "escopo",
        "comparacao",
        "requisitos",
        "decisoes",
        "tarefas",
        "fluxo",
        "progresso",
        "impacto",
        "conformidade",
        "grafo",
    ];
    const PREFIXES: &[&str] = &[
        "delta:",
        "requisito:",
        "cenario:",
        "tarefa:",
        "decisao:",
        "no:",
    ];

    pub fn item(v: &Value, c: &str, ctx: &mut Ctx) -> R {
        line(300)(v, c, ctx)?;
        if !PREFIXES
            .iter()
            .any(|p| v.as_str().unwrap_or_default().starts_with(p))
        {
            return fail(
                c,
                format!("invalid normative reference: {}", repr(v)),
                &format!("Use {}", PREFIXES.join(", ")),
                BAD_REFERENCE,
            );
        }
        Ok(())
    }

    pub fn requires_change(doc: &Map<String, Value>, ctx: &mut Ctx) -> R {
        if !doc.contains_key("mudanca") && ctx.blocks.values().any(|b| s(b, "tipo") == "norma") {
            return fail(
                "mudanca",
                "'norma' blocks only exist in a Change canvas",
                "Publish it with kg_change_publish_canvas (or remove the block)",
                BAD_REFERENCE,
            );
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ editorial inspection

mod editorial {
    use super::*;

    const RELATIVE_DATES: &[&str] = &[
        "anteontem",
        "ontem",
        "amanha",
        "semana passada",
        "semana retrasada",
        "proxima semana",
        "semana que vem",
        "esta semana",
        "essa semana",
        "mes passado",
        "proximo mes",
        "mes que vem",
        "este mes",
        "neste mes",
        "ano passado",
        "ano que vem",
        "recentemente",
        "ultimamente",
        "ha pouco",
        "ha pouco tempo",
        "yesterday",
        "tomorrow",
        "last week",
        "next week",
        "this week",
        "last month",
        "next month",
        "this month",
        "last year",
        "next year",
        "recently",
        "lately",
    ];
    const STRUCTURAL: &[&str] = &[
        "id",
        "tipo",
        "no",
        "nos",
        "variante",
        "composicao",
        "densidade",
        "importancia",
        "padrao",
        "natureza",
        "procedencia",
        "linguagem",
        "hash",
        "commit",
        "codigo",
        "arquivo",
        "tema",
        "op",
        "de",
        "para",
        "pai",
        "raiz",
        "bloco",
        "aresta",
        "passo",
        "canvas",
        "pagina",
        "indice",
        "tendencia",
        "direcao",
        "distribuicao",
        "enfase",
        "estado",
        "papel",
    ];
    const OUTSIDE: &[&str] = &["fontes", "documentacao", "tags", "semantica", "nos"];

    fn skip(path: &str, k: &str) -> bool {
        SYSTEM_FIELDS.contains(&k) || (path.is_empty() && OUTSIDE.contains(&k))
    }

    /// `(path, text)` of every readable text, without metadata, code or sources.
    fn texts_of(v: &Value, path: &str, k: &str, out: &mut Vec<(String, String)>) {
        match v {
            Value::String(t) => {
                if !STRUCTURAL.contains(&k) {
                    out.push((path.to_string(), t.clone()));
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    texts_of(x, &idx(path, i), k, out);
                }
            }
            Value::Object(o) => {
                for (key_name, x) in o {
                    if skip(path, key_name) {
                        continue;
                    }
                    texts_of(x, &key(path, key_name), key_name, out);
                }
            }
            _ => {}
        }
    }

    fn texts(v: &Value) -> Vec<(String, String)> {
        let mut out = Vec::new();
        texts_of(v, "", "", &mut out);
        out
    }

    /// `(path, object)` of every object, in order.
    fn objects<'v>(v: &'v Value, path: &str, out: &mut Vec<(String, &'v Value)>) {
        match v {
            Value::Object(o) => {
                out.push((path.to_string(), v));
                for (k, x) in o {
                    if skip(path, k) {
                        continue;
                    }
                    objects(x, &key(path, k), out);
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    objects(x, &idx(path, i), out);
                }
            }
            _ => {}
        }
    }

    fn all_objects(v: &Value) -> Vec<(String, &Value)> {
        let mut out = Vec::new();
        objects(v, "", &mut out);
        out
    }

    fn without(doc: &Map<String, Value>, keys: &[&str]) -> Value {
        Value::Object(
            doc.iter()
                .filter(|(k, _)| !keys.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        )
    }

    fn cited_nodes(doc: &Map<String, Value>, ctx: &Ctx) -> HashSet<String> {
        let mut out: HashSet<String> = doc
            .get("nos")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let rest = without(doc, &["nos", "roteiro"]);
        for (_, o) in all_objects(&rest) {
            let mut found: Vec<&str> = o.get("no").and_then(Value::as_str).into_iter().collect();
            if s(o, "tipo") == "grafo" {
                found.extend(arr(o, "nos").iter().filter_map(Value::as_str));
            }
            for x in found {
                if is_node_id(x) && ctx.o.nodes.as_ref().is_none_or(|n| n.contains(x)) {
                    out.insert(x.to_string());
                }
            }
        }
        out
    }

    fn verified(doc: &Map<String, Value>, ctx: &mut Ctx) {
        if doc
            .get("fontes")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
            || !cited_nodes(doc, ctx).is_empty()
        {
            return;
        }
        let whole = Value::Object(doc.clone());
        let unsupported: Vec<String> = all_objects(&whole)
            .into_iter()
            .filter(|(_, o)| s(o, "procedencia") == "verificado")
            .map(|(c, _)| c)
            .collect();
        for c in unsupported.iter().take(VERIFIED_WARNINGS) {
            ctx.editorial(
                c,
                "EDITORIAL_VERIFICADO_SEM_SUSTENTACAO",
                "procedência 'verificado' sem fonte nem nó citado no canvas",
                "Acrescente a fonte em 'fontes' ou o nó em 'nos' que sustenta o item, ou use 'inferido' ou 'hipotetico'",
            );
        }
        if unsupported.len() > VERIFIED_WARNINGS {
            ctx.editorial(
                &unsupported[VERIFIED_WARNINGS],
                "EDITORIAL_VERIFICADO_SEM_SUSTENTACAO",
                format!(
                    "mais {} itens 'verificado' sem fonte nem nó citado (avisos omitidos)",
                    unsupported.len() - VERIFIED_WARNINGS
                ),
                "Acrescente fontes ou nós ao canvas, ou troque a procedência",
            );
        }
    }

    fn is_word(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    /// Relative-date phrases in `t` (already normalized), as the legacy regex alternation finds them.
    fn relative_dates(t: &str) -> Vec<&'static str> {
        let mut phrases = RELATIVE_DATES.to_vec();
        phrases.sort_by_key(|p| std::cmp::Reverse(p.len()));
        let mut found: Vec<&'static str> = Vec::new();
        let mut i = 0;
        while i < t.len() {
            let before_ok = t[..i].chars().next_back().is_none_or(|c| !is_word(c));
            let mut advanced = false;
            if before_ok {
                for p in &phrases {
                    if t[i..].starts_with(p)
                        && t[i + p.len()..].chars().next().is_none_or(|c| !is_word(c))
                    {
                        if !found.contains(p) {
                            found.push(p);
                        }
                        i += p.len();
                        advanced = true;
                        break;
                    }
                }
            }
            if !advanced {
                i += t[i..].chars().next().map(char::len_utf8).unwrap_or(1);
            }
        }
        found
    }

    fn dates(doc: &Map<String, Value>, ctx: &mut Ctx) {
        let rx = regexes();
        for (path, t) in texts(&Value::Object(doc.clone())) {
            let no_code = rx
                .inline
                .replace_all(&rx.fenced.replace_all(&t, " "), " ")
                .to_string();
            let found = relative_dates(&normal(&no_code));
            if !found.is_empty() {
                ctx.editorial(
                    &path,
                    "EDITORIAL_DATA_RELATIVA",
                    format!("data relativa no texto: {}", found.iter().map(|a| format!("'{a}'")).collect::<Vec<_>>().join(", ")),
                    "Documentos duram mais que o dia em que foram escritos: use a data (AAAA-MM-DD) ou o marco (versão, commit)",
                );
            }
        }
    }

    pub fn term_present(term: &str, t: &str) -> bool {
        if term.is_empty() {
            return true;
        }
        let mut start = 0;
        while let Some(p) = t[start..].find(term) {
            let a = start + p;
            let end = a + term.len();
            let before = t[..a].chars().next_back().is_none_or(|c| !is_word(c));
            let after = t[end..].chars().next().is_none_or(|c| !is_word(c));
            if before && after {
                return true;
            }
            start = a + t[a..].chars().next().map(char::len_utf8).unwrap_or(1);
        }
        false
    }

    fn terms(doc: &Map<String, Value>, ctx: &mut Ctx) {
        let list = arr(field(&Value::Object(doc.clone()), "semantica"), "termos").to_vec();
        if list.is_empty() {
            return;
        }
        let body = normal(
            &texts(&without(doc, &["semantica"]))
                .into_iter()
                .map(|(_, t)| t)
                .collect::<Vec<_>>()
                .join(" "),
        );
        for (i, t) in list.iter().enumerate() {
            if !term_present(&normal(s(t, "texto")), &body) {
                ctx.editorial(
                    &key(&idx("semantica.termos", i), "texto"),
                    "EDITORIAL_TERMO_AUSENTE",
                    format!("termo de leitura ausente do texto: '{}'", s(t, "texto")),
                    "Use a expressão como aparece no texto do documento (o destaque é literal) ou remova o termo",
                );
            }
        }
    }

    fn source_path(f: &Value) -> String {
        if f.is_object() {
            for k in ["caminho", "url", "referencia"] {
                if let Some(v) = f.get(k).and_then(Value::as_str).filter(|v| !v.is_empty()) {
                    return v.to_string();
                }
            }
            return String::new();
        }
        let text = f
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| f.to_string());
        let mut parts: Vec<&str> = text.split(':').collect();
        if parts[0] == "codigo" && parts.len() > 2 {
            parts.drain(..2);
        } else if ["doc", "pesquisa", "conversa", "codigo"].contains(&parts[0]) {
            parts.remove(0);
        }
        if parts.len() > 1 && regexes().line_range.is_match(parts[parts.len() - 1]) {
            parts.pop();
        }
        parts.join(":")
    }

    struct Mentions {
        sources: HashSet<String>,
        nodes: HashSet<String>,
        stems: HashSet<String>,
    }

    fn top_mentions(doc: &Map<String, Value>, ctx: &Ctx) -> Mentions {
        let mut sources = HashSet::new();
        for f in doc
            .get("fontes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let c = source_path(f).trim().to_lowercase();
            let tail = c.rsplit('/').next().unwrap_or(&c).to_string();
            for t in [c.clone(), tail] {
                if t.chars().count() >= 3 {
                    sources.insert(t);
                }
            }
        }
        let mut nodes = HashSet::new();
        for nid in doc
            .get("nos")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let slug = nid.split_once(':').map(|(_, s)| s).unwrap_or(nid);
            let title = ctx.o.node_titles.get(nid).cloned().unwrap_or_default();
            for t in [nid, slug, title.as_str()] {
                let t = normal(t);
                if t.chars().count() >= 3 {
                    nodes.insert(t);
                }
            }
        }
        let stems = sources
            .iter()
            .filter_map(|f| {
                let name = f.rsplit('/').next().unwrap_or(f);
                name.contains('.')
                    .then(|| normal(name.rsplit_once('.').map(|(a, _)| a).unwrap_or(name)))
            })
            .filter(|r| r.chars().count() >= 4)
            .collect();
        Mentions {
            sources,
            nodes,
            stems,
        }
    }

    fn anchored(section: &Value, m: &Mentions) -> bool {
        for (_, o) in all_objects(section) {
            if s(o, "tipo") == "grafo" || o.get("no").and_then(Value::as_str).is_some() {
                return true;
            }
            if s(o, "tipo") == "codigo"
                && o.get("arquivo")
                    .and_then(Value::as_str)
                    .is_some_and(|a| !a.is_empty())
            {
                return true;
            }
            if s(o, "padrao") == "codigo-anotado" {
                return true;
            }
        }
        let ts: Vec<String> = texts(section).into_iter().map(|(_, t)| t).collect();
        if ts
            .iter()
            .any(|t| regexes().source_in_text.is_match(t) || t.contains("#sel="))
        {
            return true;
        }
        let raw = ts.join(" ").to_lowercase();
        if m.sources.iter().any(|f| raw.contains(f.as_str())) {
            return true;
        }
        let norm = normal(&raw);
        m.nodes
            .iter()
            .chain(m.stems.iter())
            .any(|n| term_present(n, &norm))
            || m.stems
                .iter()
                .any(|r| term_present(&format!("{r}s"), &norm))
    }

    fn sections(doc: &Map<String, Value>, ctx: &mut Ctx) {
        let secs = doc
            .get("secoes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if secs.len() < 2 {
            return;
        }
        let m = top_mentions(doc, ctx);
        for (i, sec) in secs.iter().enumerate() {
            if !anchored(sec, &m) {
                ctx.editorial(
                    &idx("secoes", i),
                    "EDITORIAL_SECAO_SEM_ANCORA",
                    format!("seção '{}' sem nó, fonte nem recorte do grafo", s(sec, "id")),
                    "Inclua um bloco 'grafo' ou um cartão/diagrama com 'no', um trecho de código com 'arquivo' ou cite no texto uma fonte (nome do arquivo) ou um nó do canvas",
                );
            }
        }
    }

    fn metrics(doc: &Map<String, Value>, ctx: &mut Ctx) {
        let whole = Value::Object(doc.clone());
        let found: Vec<(String, String)> = all_objects(&whole)
            .into_iter()
            .filter(|(_, o)| {
                s(o, "tipo") == "metrica"
                    && o.get("contexto")
                        .is_none_or(|c| c.as_str() == Some("") || c.is_null())
            })
            .filter(|(_, o)| match o.get("valor") {
                Some(Value::Number(_)) => true,
                Some(Value::String(v)) => regexes().bare_number.is_match(v),
                _ => false,
            })
            .map(|(c, o)| (c, s(o, "rotulo").to_string()))
            .collect();
        for (c, label) in found {
            ctx.editorial(
                &c,
                "EDITORIAL_METRICA_SEM_UNIDADE",
                format!("métrica '{label}' sem unidade no valor nem contexto"),
                "Escreva a unidade no valor (ex.: '312 s', '97%') ou explique em 'contexto' o que foi medido",
            );
        }
    }

    fn decode(t: &str) -> String {
        let bytes = t.replace('+', " ").into_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && i + 2 < bytes.len()
                && let Ok(b) = u8::from_str_radix(
                    std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"),
                    16,
                )
            {
                out.push(b);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).to_string()
    }

    fn query(fragment: &str) -> HashMap<String, String> {
        let mut out = HashMap::new();
        for pair in fragment.split('&') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            if v.is_empty() {
                continue;
            }
            out.entry(decode(k)).or_insert_with(|| decode(v));
        }
        out
    }

    fn links(doc: &Map<String, Value>, ctx: &mut Ctx) {
        if ctx.o.canvases.is_none() && ctx.o.nodes.is_none() {
            return;
        }
        let own: HashSet<String> = doc
            .get("secoes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|x| s(x, "id").to_string())
            .collect();
        let mut findings: Vec<(String, String, String)> = Vec::new();
        for (path, t) in texts(&Value::Object(doc.clone())) {
            for m in regexes().md_link.captures_iter(&t) {
                let href = &m[1];
                if !href.contains('#')
                    || !(href.starts_with('#') || href.starts_with("index.html#"))
                {
                    continue;
                }
                let q = query(href.split_once('#').map(|(_, f)| f).unwrap_or_default());
                let (target, section, node) = (q.get("c"), q.get("secao"), q.get("sel"));
                if let (Some(n), Some(nodes)) = (node, &ctx.o.nodes)
                    && !nodes.contains(n)
                {
                    findings.push((
                        path.clone(),
                        format!("link para nó inexistente: {n}"),
                        "Corrija o id do nó (kg_search) ou remova o link".into(),
                    ));
                }
                if let (Some(t), Some(cs)) = (target, &ctx.o.canvases)
                    && ctx.o.canvas_id.as_ref() != Some(t)
                    && !cs.contains_key(t)
                {
                    findings.push((
                        path.clone(),
                        format!("link para canvas inexistente: {t}"),
                        "Confira o id com 'canvas_list' ou remova o link".into(),
                    ));
                    continue;
                }
                if let Some(sec) = section {
                    let existing: HashSet<String> = match target {
                        None => own.clone(),
                        Some(t) if ctx.o.canvas_id.as_ref() == Some(t) => own.clone(),
                        Some(t) => match &ctx.o.canvases {
                            Some(cs) => cs.get(t).cloned().unwrap_or_default(),
                            None => continue,
                        },
                    };
                    if !existing.contains(sec) {
                        let mut all: Vec<_> = existing.into_iter().collect();
                        all.sort();
                        let shown = if all.is_empty() {
                            "(nenhuma)".to_string()
                        } else {
                            all.join(", ")
                        };
                        let suffix = target.map(|t| format!(" (canvas {t})")).unwrap_or_default();
                        findings.push((
                            path.clone(),
                            format!("link para seção inexistente: {sec}{suffix}"),
                            format!("Seções disponíveis: {shown}"),
                        ));
                    }
                }
            }
        }
        for (p, m, h) in findings {
            ctx.editorial(&p, "EDITORIAL_LINK_INEXISTENTE", m, &h);
        }
    }

    pub fn verify(doc: &Map<String, Value>, ctx: &mut Ctx) -> R {
        verified(doc, ctx);
        dates(doc, ctx);
        terms(doc, ctx);
        sections(doc, ctx);
        metrics(doc, ctx);
        links(doc, ctx);
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn relative_dates_like_the_regex() {
            assert_eq!(
                relative_dates("ontem e semana passada, nao ontemx"),
                vec!["ontem", "semana passada"]
            );
            assert_eq!(relative_dates("ha pouco tempo"), vec!["ha pouco tempo"]);
            assert!(relative_dates("hoje").is_empty());
            assert!(term_present("api", "a api rest") && !term_present("api", "rapid"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(doc: Value) -> Vec<Value> {
        validate(&doc, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"))
    }

    fn err(doc: Value, o: &Options) -> KgError {
        validate(&doc, o).expect_err("should fail")
    }

    #[test]
    fn schema_errors_carry_code_and_path() {
        let w = ok(
            json!({"versao": 1, "titulo": "T", "nos": ["concept:a"], "blocos": [{"id": "a", "tipo": "markdown", "texto": "x"}]}),
        );
        assert!(w.is_empty(), "{w:?}");
        let o = Options::default();
        let e = err(
            json!({"versao": 1, "titulo": "T", "blocos": [{"id": "a", "tipo": "lista", "itens": ["x", 3]}]}),
            &o,
        );
        assert_eq!(
            (e.code.as_str(), e.path.as_deref()),
            (INVALID, Some("blocos[0].itens[1]"))
        );
        let e = err(
            json!({"versao": 1, "titulo": "T", "blocos": [{"id": "a", "tipo": "markdown", "texto": "x", "extra": 1}]}),
            &o,
        );
        assert_eq!(e.path.as_deref(), Some("blocos[0].extra"));
        let e = err(
            json!({"versao": 1, "titulo": "T", "id": "x", "blocos": []}),
            &o,
        );
        assert_eq!(
            (e.code.as_str(), e.path.as_deref()),
            (SYSTEM_FIELD, Some("id"))
        );
        let e = err(json!({"versao": 2, "titulo": "T", "blocos": []}), &o);
        assert_eq!(e.code, VERSION_UNSUPPORTED);
        let e = err(json!({"versao": 1, "titulo": "T", "blocos": []}), &o);
        assert_eq!(e.path.as_deref(), Some("blocos"));
        let e = err(
            json!({"versao": 1, "titulo": "T", "blocos": [{"id": "a", "tipo": "markdown", "texto": "x"}, {"id": "a", "tipo": "markdown", "texto": "y"}]}),
            &o,
        );
        assert_eq!(
            (e.code.as_str(), e.path.as_deref()),
            (DUPLICATE, Some("blocos[1].id"))
        );
        let e = err(
            json!({"versao": 1, "titulo": "T", "blocos": [{"id": "a", "tipo": "markdown", "texto": "[[preencher: blocos[0].texto — o resumo]]"}]}),
            &o,
        );
        assert_eq!(
            (e.code.as_str(), e.path.as_deref()),
            (PENDING_MARKER, Some("blocos[0].texto"))
        );
        assert_eq!(e.errors.as_ref().map(|v| v.len()), Some(1));
        let e = err(
            json!({"versao": 1, "titulo": "T", "blocos": [{"id": "a", "tipo": "markdown", "texto": "password = hunter2hunter2"}]}),
            &o,
        );
        assert_eq!(
            (e.code.as_str(), e.path.as_deref()),
            (SECRET, Some("blocos[0].texto"))
        );
        let confirmed = Options {
            secret_confirmed: true,
            ..Default::default()
        };
        assert!(validate(&json!({"versao": 1, "titulo": "T", "blocos": [{"id": "a", "tipo": "markdown", "texto": "password = hunter2hunter2"}]}), &confirmed).is_ok());
        let known = Options {
            nodes: Some(HashSet::from(["concept:a".to_string()])),
            ..Default::default()
        };
        let e = err(
            json!({"versao": 1, "titulo": "T", "nos": ["concept:b"], "blocos": [{"id": "a", "tipo": "markdown", "texto": "x"}]}),
            &known,
        );
        assert_eq!(
            (e.code.as_str(), e.path.as_deref()),
            (BAD_REFERENCE, Some("nos[0]"))
        );
    }

    #[test]
    fn visuals_diagrams_and_scripts() {
        let o = Options::default();
        let doc =
            |b: Value| json!({"versao": 1, "titulo": "T", "nos": ["concept:a"], "blocos": [b]});
        ok(doc(
            json!({"id": "v", "tipo": "visual", "padrao": "barras", "dados": {"categorias": ["a", "b"], "series": [{"id": "s", "rotulo": "S", "valores": [1, 2]}]}}),
        ));
        let e = err(
            doc(
                json!({"id": "v", "tipo": "visual", "padrao": "barras", "dados": {"categorias": ["a", "b"], "series": [{"id": "s", "rotulo": "S", "valores": [1]}]}}),
            ),
            &o,
        );
        assert_eq!(e.path.as_deref(), Some("blocos[0].dados.series[0]"));
        let e = err(
            doc(
                json!({"id": "v", "tipo": "visual", "padrao": "causa-efeito", "dados": {
                "fatores": [{"id": "a", "rotulo": "A", "natureza": "causa"}, {"id": "b", "rotulo": "B", "natureza": "efeito"}],
                "ligacoes": [{"id": "l1", "de": "a", "para": "b"}, {"id": "l2", "de": "b", "para": "a"}]}}),
            ),
            &o,
        );
        assert_eq!(
            e.path.as_deref(),
            Some("blocos[0].dados.ligacoes[1]"),
            "{e:?}"
        );
        let e = err(
            doc(
                json!({"id": "v", "tipo": "visual", "padrao": "sequencia", "dados": {
            "participantes": [{"id": "a", "rotulo": "A"}, {"id": "a", "rotulo": "B"}], "mensagens": [{"id": "m", "de": "a", "para": "a", "rotulo": "x"}]}}),
            ),
            &o,
        );
        assert_eq!(
            (e.code.as_str(), e.path.as_deref()),
            (DUPLICATE, Some("blocos[0].dados.participantes[1].id"))
        );
        let diagram = json!({"id": "d", "tipo": "diagrama", "nos": [{"id": "api", "rotulo": "API"}, {"id": "db", "rotulo": "DB"}], "arestas": [{"de": "api", "para": "db"}]});
        let script = json!({"cenas": [{"id": "c1", "passos": [{"id": "p1", "explicacao": "x", "operacoes": [
            {"op": "revelar", "alvo": {"bloco": "d", "no": "api"}},
            {"op": "revelar", "alvo": {"bloco": "d", "aresta": "api->db"}, "transicao": "fade", "duracao_ms": 300}]}]}]});
        ok(
            json!({"versao": 1, "titulo": "T", "nos": ["concept:a"], "blocos": [diagram.clone()], "roteiro": script}),
        );
        let bad = json!({"cenas": [{"id": "c1", "passos": [{"id": "p1", "explicacao": "x", "operacoes": [{"op": "revelar", "alvo": {"bloco": "d", "no": "nope"}}]}]}]});
        let e = err(
            json!({"versao": 1, "titulo": "T", "blocos": [diagram], "roteiro": bad}),
            &o,
        );
        assert_eq!(
            (e.code.as_str(), e.path.as_deref()),
            (
                BAD_REFERENCE,
                Some("roteiro.cenas[0].passos[0].operacoes[0].alvo.no")
            )
        );
        let e = err(
            doc(json!({"id": "n", "tipo": "norma", "visao": "escopo", "itens": ["requisito:x"]})),
            &o,
        );
        assert_eq!(e.path.as_deref(), Some("mudanca"));
    }

    #[test]
    fn editorial_warnings_and_strict() {
        let doc = json!({"versao": 1, "titulo": "T", "nos": ["concept:a"], "secoes": [
            {"id": "s1", "titulo": "Um", "blocos": [{"id": "a", "tipo": "markdown", "texto": "Mudou ontem."}]},
            {"id": "s2", "titulo": "Dois", "blocos": [{"id": "b", "tipo": "metrica", "rotulo": "Tempo", "valor": 312}]}]});
        let w = ok(doc.clone());
        let codes: Vec<&str> = w.iter().filter_map(|x| x["code"].as_str()).collect();
        assert!(
            codes.contains(&"EDITORIAL_DATA_RELATIVA")
                && codes.contains(&"EDITORIAL_METRICA_SEM_UNIDADE")
                && codes.contains(&"EDITORIAL_SECAO_SEM_ANCORA"),
            "{codes:?}"
        );
        let e = err(
            doc,
            &Options {
                strict: true,
                ..Default::default()
            },
        );
        assert_eq!(e.code, EDITORIAL_STRICT);
        assert!(e.errors.unwrap().len() >= 3);
    }

    /// Parity with the legacy validator: `KG_DSL_CASES=cases.json KG_DSL_OUT=out.json cargo test -p kg-core dsl_parity`.
    #[test]
    fn dsl_parity() {
        let (Ok(cases), Ok(out)) = (std::env::var("KG_DSL_CASES"), std::env::var("KG_DSL_OUT"))
        else {
            return;
        };
        let cases: Vec<Value> =
            serde_json::from_str(&std::fs::read_to_string(cases).unwrap()).unwrap();
        let mut results = Vec::new();
        for c in &cases {
            let set = |k: &str| {
                c.get(k).and_then(Value::as_array).map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect::<HashSet<_>>()
                })
            };
            let o = Options {
                allow_system: true,
                strict: c["strict"].as_bool().unwrap_or(false),
                nodes: set("nodes"),
                relation_types: set("rels").filter(|r| !r.is_empty()).map(|r| {
                    let order: Vec<String> = c["rels"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect();
                    order.into_iter().filter(|x| r.contains(x)).collect()
                }),
                canvases: c.get("canvases").and_then(Value::as_object).map(|m| {
                    m.iter()
                        .map(|(k, v)| {
                            (
                                k.clone(),
                                v.as_array()
                                    .unwrap()
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_string)
                                    .collect(),
                            )
                        })
                        .collect()
                }),
                canvas_id: c
                    .get("canvasId")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                node_titles: c
                    .get("titles")
                    .and_then(Value::as_object)
                    .map(|m| {
                        m.iter()
                            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                            .collect()
                    })
                    .unwrap_or_default(),
                obsolete_nodes: set("obsolete").unwrap_or_default(),
                domains: set("domains"),
                ..Default::default()
            };
            results.push(match validate(&c["doc"], &o) {
                Ok(w) => {
                    let mut w: Vec<Value> = w.iter().map(|x| json!([x["level"], x.get("code").cloned().unwrap_or(Value::Null), x["path"]])).collect();
                    w.sort_by_key(|x| x.to_string());
                    json!({"name": c["name"], "error": null, "warnings": w})
                }
                Err(e) => json!({"name": c["name"], "error": [e.code, e.path.unwrap_or_default(), e.errors.map(|x| x.len()).unwrap_or(0)], "warnings": []}),
            });
        }
        std::fs::write(out, serde_json::to_string(&results).unwrap()).unwrap();
    }

    #[test]
    fn size_matches_python_dumps() {
        // json.dumps({"a": [1, "é"], "b": None}, ensure_ascii=False, sort_keys=True) == '{"a": [1, "é"], "b": null}'
        assert_eq!(
            size_bytes(&json!({"b": null, "a": [1, "é"]})),
            r#"{"a": [1, "é"], "b": null}"#.len()
        );
    }
}
