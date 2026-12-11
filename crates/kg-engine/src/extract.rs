//! Structural extraction orchestration: it runs the extractors (pure readers) over the configured
//! repositories and is the only part that touches the graph. It creates or updates the nodes tagged
//! `extracted`, links the owning service to every item, relocates sources that moved and marks as
//! obsolete what vanished from the code, or as suspect when the extractor cannot say it vanished
//! (uninterpreted items, missing dependency): uncertainty never obsoletes. Nodes without the tag
//! (written or adopted by agents) never get their title, summary, details or sources rewritten; they
//! only gain the missing source and edges.
//!
//! The configuration lives in the schema (`extraction`, legacy sub-keys kept as written by the
//! original tool). The last-run state is a document written in the same transaction as the graph, and
//! only when something changed: a second run over unchanged code changes nothing.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use kg_core::lifecycle;
use kg_core::model::{DomainOrigin, Edge, Node, Source, SourceKind, Status};
use kg_core::ops::{self, Ctx};
use kg_core::schema::Schema;
use kg_core::time::{self, Timestamp};
use kg_core::{ChangeSet, Graph, HistoryKind, KgError, ReviewResult, Result, secrets, sources};
use regex::Regex;
use serde_json::{Value, json};

use crate::extraction::contract::{
    Cache, Extracted, ExtractorOptions, Item, KAFKA_TOPICS, ROUTES_GO, SQL_MIGRATIONS,
    Uninterpreted, read_text,
};
use crate::extraction::{go_routes, kafka_topics, sql_migrations};
use crate::{Kg, MAX_ATTEMPTS, WriteMeta, journal_for, store_error};

const TAG: &str = "extracted";
const NOTE: &str = "extração automática";
const NOTE_VANISHED: &str = "não encontrado na extração";
const NOTE_END: &str = "nó de destino/origem não encontrado na extração";
const DEFAULT_BY: &str = "kg extract";
const PROXIMITY: f64 = 0.7;
const WARN_DAYS: f64 = 30.0;
const STATE_KIND: &str = "extraction";
const STATE_ID: &str = "state";
const DEFAULT_IGNORE: &[&str] = &[
    "*_test.go",
    "vendor/",
    "mocks/",
    "testdata/",
    "node_modules/",
    ".*/",
    "_*/",
    "*.down.sql",
];
const HINT_CONFIGURE: &str = "Acrescente ao schema do projeto: \"extraction\": {\"extratores\": [\"rotas-go\", \"migracoes-sql\", \"topicos-kafka\"], \"repos\": [\"<repo>\"]} — cada repo precisa de um nó service:<repo> no grafo; opcionais: \"ignorar\" (padrões de arquivo) e \"opcoes\" por extrator.";
/// Relation → label of the "who uses it" part of the summary.
const LABELS: &[(&str, &str)] = &[
    ("exposes", "Exposta por"),
    ("persists-to", "Persistida por"),
    ("publishes", "Publicado por"),
    ("consumes", "Consumido por"),
    ("related-to", "Declarado em"),
];
const DOMAIN_PRIORITY: &[&str] = &["publishes", "exposes", "persists-to", "consumes", "related-to"];
const REPORT_KEYS: &[&str] = &[
    "created",
    "updated",
    "relocated",
    "obsolete",
    "obsolescenceDeferred",
    "suspect",
    "edges",
    "uninterpreted",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum OptionKind {
    List,
    Regex,
}

/// What each extractor creates and accepts: (name, node type, relations, options).
type ExtractorInfo = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [(&'static str, &'static str, OptionKind)],
);
const EXTRACTORS: &[ExtractorInfo] = &[
    (
        ROUTES_GO,
        "endpoint",
        &["exposes"],
        &[("ignorarRotas", "ignoreRoutes", OptionKind::List)],
    ),
    (
        SQL_MIGRATIONS,
        "table",
        &["persists-to"],
        &[("arquivos", "files", OptionKind::List)],
    ),
    (
        KAFKA_TOPICS,
        "event",
        &["publishes", "consumes", "related-to"],
        &[
            ("constantesDe", "constantsFrom", OptionKind::List),
            ("padraoConstante", "constantPattern", OptionKind::Regex),
        ],
    ),
];

fn info(name: &str) -> Option<&'static ExtractorInfo> {
    EXTRACTORS.iter().find(|e| e.0 == name)
}

fn known() -> String {
    EXTRACTORS.iter().map(|e| e.0).collect::<Vec<_>>().join(", ")
}

/// Extractor that owns a node id (`endpoint:`/`table:`/`event:`, legacy prefixes included).
fn extractor_of(id: &str) -> Option<&'static str> {
    match id.split(':').next()? {
        "endpoint" => Some(ROUTES_GO),
        "table" | "tabela" => Some(SQL_MIGRATIONS),
        "event" | "evento" => Some(KAFKA_TOPICS),
        _ => None,
    }
}

// ------------------------------------------------------------------ configuration

#[derive(Debug, Clone)]
struct RepoCfg {
    repo: String,
    service: String,
    extractors: Vec<String>,
    ignore: Vec<String>,
}

#[derive(Debug, Clone)]
struct Config {
    repos: Vec<RepoCfg>,
    options: BTreeMap<String, serde_json::Map<String, Value>>,
}

fn bad(path: &str, message: impl Into<String>, hint: &str) -> KgError {
    let e = KgError::new("EXTRACTION_CONFIG_INVALID", message).at(path);
    if hint.is_empty() { e } else { e.hint(hint) }
}

fn pick<'a>(obj: &'a serde_json::Map<String, Value>, names: &[&str]) -> Option<&'a Value> {
    names.iter().find_map(|n| obj.get(*n))
}

fn text_list(value: &Value, path: &str, may_be_empty: bool) -> Result<Vec<String>> {
    let items = value
        .as_array()
        .filter(|a| a.iter().all(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())))
        .ok_or_else(|| bad(path, "deve ser uma lista de textos não vazios", ""))?;
    let list: Vec<String> = items.iter().filter_map(|v| v.as_str().map(String::from)).collect();
    if !may_be_empty && list.is_empty() {
        return Err(bad(path, "não pode ser vazia", ""));
    }
    if list.iter().collect::<HashSet<_>>().len() != list.len() {
        return Err(bad(path, "tem itens repetidos", ""));
    }
    Ok(list)
}

fn extractor_names(value: &Value, path: &str) -> Result<Vec<String>> {
    let names = text_list(value, path, false)?;
    for (i, n) in names.iter().enumerate() {
        if info(n).is_none() {
            return Err(bad(
                &format!("{path}[{i}]"),
                format!("extrator desconhecido: {n:?}"),
                &format!("Conhecidos: {}", known()),
            ));
        }
    }
    Ok(names)
}

fn dir_name_ok(repo: &str) -> bool {
    !repo.contains('/') && !repo.starts_with('.')
}

fn parse_config(schema: &Schema) -> Result<Option<Config>> {
    let Some(raw) = schema.extra.get("extraction").or_else(|| schema.extra.get("extracao")) else {
        return Ok(None);
    };
    if raw.is_null() {
        return Ok(None);
    }
    let raw = raw
        .as_object()
        .ok_or_else(|| bad("extraction", "deve ser um objeto", HINT_CONFIGURE))?;
    const FIELDS: &[&str] = &["extratores", "extractors", "repos", "ignorar", "ignore", "opcoes", "options"];
    if let Some(extra) = raw.keys().find(|k| !FIELDS.contains(&k.as_str())) {
        return Err(bad(
            &format!("extraction.{extra}"),
            "campo desconhecido",
            "Campos: extratores, repos, ignorar, opcoes",
        ));
    }
    let (Some(extractors_raw), Some(repos_raw)) = (
        pick(raw, &["extratores", "extractors"]),
        pick(raw, &["repos"]),
    ) else {
        return Err(bad("extraction", "exige 'extratores' e 'repos'", HINT_CONFIGURE));
    };
    let extractors = extractor_names(extractors_raw, "extraction.extratores")?;
    for name in &extractors {
        let (_, node_type, relations, _) = info(name).expect("validated");
        if !schema.node_types.iter().any(|t| t == node_type) {
            return Err(bad(
                "extraction.extratores",
                format!("o extrator {name} cria nós '{node_type}', ausente em nodeTypes do schema"),
                "",
            ));
        }
        for r in *relations {
            if !schema.relation_types.iter().any(|t| t == r) {
                return Err(bad(
                    "extraction.extratores",
                    format!("o extrator {name} usa a relação '{r}', ausente em relationTypes do schema"),
                    "",
                ));
            }
        }
    }
    let mut ignore: Vec<String> = DEFAULT_IGNORE.iter().map(|s| s.to_string()).collect();
    if let Some(v) = pick(raw, &["ignorar", "ignore"]) {
        for p in text_list(v, "extraction.ignorar", true)? {
            if !ignore.contains(&p) {
                ignore.push(p);
            }
        }
    }
    let mut options = BTreeMap::new();
    if let Some(v) = pick(raw, &["opcoes", "options"]) {
        let obj = v
            .as_object()
            .ok_or_else(|| bad("extraction.opcoes", "deve ser um objeto com uma entrada por extrator", ""))?;
        for (name, ops_value) in obj {
            let path = format!("extraction.opcoes.{name}");
            let Some((_, _, _, accepted)) = info(name) else {
                return Err(bad(&path, format!("extrator desconhecido: {name:?}"), &format!("Conhecidos: {}", known())));
            };
            let ops_obj = ops_value
                .as_object()
                .ok_or_else(|| bad(&path, "deve ser um objeto", ""))?;
            let mut normalized = serde_json::Map::new();
            for (key, value) in ops_obj {
                let Some((legacy, _, kind)) = accepted.iter().find(|(l, e, _)| key == l || key == e) else {
                    let names: Vec<&str> = accepted.iter().map(|a| a.0).collect();
                    return Err(bad(
                        &format!("{path}.{key}"),
                        "opção desconhecida",
                        &format!("Opções de {name}: {}", if names.is_empty() { "(nenhuma)".into() } else { names.join(", ") }),
                    ));
                };
                match kind {
                    OptionKind::List => {
                        text_list(value, &format!("{path}.{key}"), true)?;
                    }
                    OptionKind::Regex => {
                        let pattern = value.as_str().ok_or_else(|| {
                            bad(&format!("{path}.{key}"), "deve ser uma expressão regular (texto)", "")
                        })?;
                        Regex::new(pattern).map_err(|e| {
                            bad(&format!("{path}.{key}"), format!("expressão regular inválida: {e}"), "")
                        })?;
                    }
                }
                normalized.insert((*legacy).to_string(), value.clone());
            }
            options.insert(name.clone(), normalized);
        }
    }
    let repos_list = repos_raw
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or_else(|| bad("extraction.repos", "deve ser uma lista não vazia de repositórios", HINT_CONFIGURE))?;
    let (mut repos, mut seen, mut services) = (Vec::new(), HashSet::new(), HashMap::new());
    for (i, r) in repos_list.iter().enumerate() {
        let path = format!("extraction.repos[{i}]");
        let obj = match r {
            Value::String(s) => json!({"repo": s}).as_object().cloned().unwrap_or_default(),
            Value::Object(o) => o.clone(),
            _ => serde_json::Map::new(),
        };
        let Some(repo) = obj.get("repo").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
            return Err(bad(&path, "deve ser o nome do repositório ou {\"repo\": ..., \"servico\"?: ..., \"extratores\"?: [...]}", ""));
        };
        if let Some(extra) = obj
            .keys()
            .find(|k| !["repo", "servico", "service", "extratores", "extractors", "ignorar", "ignore"].contains(&k.as_str()))
        {
            return Err(bad(
                &format!("{path}.{extra}"),
                "campo desconhecido",
                "Campos: repo, servico, extratores, ignorar",
            ));
        }
        if !dir_name_ok(repo) {
            return Err(bad(
                &format!("{path}.repo"),
                format!("nome de repositório inválido: {repo:?}"),
                "Use o nome do diretório do repositório",
            ));
        }
        if !seen.insert(repo.to_string()) {
            return Err(bad(&path, format!("repositório repetido: {repo}"), ""));
        }
        let service = match pick(&obj, &["servico", "service"]).and_then(Value::as_str).filter(|s| !s.is_empty()) {
            Some(s) => s.to_string(),
            None => format!("service:{}", kg_core::text::slugify(repo)),
        };
        if !(service.starts_with("service:") || service.starts_with("servico:")) {
            return Err(bad(&format!("{path}.servico"), "deve ser um id service:<slug>", ""));
        }
        if let Some(other) = services.get(&service) {
            return Err(bad(
                &format!("{path}.servico"),
                format!("o serviço {service} já é dono de {other}"),
                "Cada repositório precisa de um serviço próprio: a extração obsoleta o que um repo não produz, e dois repos no mesmo serviço se apagariam",
            ));
        }
        services.insert(service.clone(), repo.to_string());
        let own = match pick(&obj, &["extratores", "extractors"]) {
            Some(v) => extractor_names(v, &format!("{path}.extratores"))?,
            None => extractors.clone(),
        };
        if let Some(outside) = own.iter().find(|n| !extractors.contains(n)) {
            return Err(bad(
                &format!("{path}.extratores"),
                format!("extrator {outside} não está em extraction.extratores"),
                "",
            ));
        }
        let mut repo_ignore = ignore.clone();
        if let Some(v) = pick(&obj, &["ignorar", "ignore"]) {
            for p in text_list(v, &format!("{path}.ignorar"), true)? {
                if !repo_ignore.contains(&p) {
                    repo_ignore.push(p);
                }
            }
        }
        repos.push(RepoCfg { repo: repo.to_string(), service, extractors: own, ignore: repo_ignore });
    }
    for (name, ops_map) in &options {
        if let Some(list) = ops_map.get("constantesDe").and_then(Value::as_array) {
            for (i, r) in list.iter().filter_map(Value::as_str).enumerate() {
                if !dir_name_ok(r) {
                    return Err(bad(
                        &format!("extraction.opcoes.{name}.constantesDe[{i}]"),
                        format!("nome de repositório inválido: {r:?}"),
                        "",
                    ));
                }
            }
        }
    }
    Ok(Some(Config { repos, options }))
}

// ------------------------------------------------------------------ sources

fn code_source(repo: &str, path: Option<String>) -> Source {
    Source {
        kind: SourceKind::Code,
        repo: Some(repo.to_string()),
        path,
        lines: None,
        url: None,
        reference: None,
        hash: None,
        commit: None,
        uncommitted: false,
        at: None,
    }
}

fn repo_dir(root: &Path, repo: &str) -> PathBuf {
    sources::repo_dir(root, &code_source(repo, None))
}

/// Source of the item's declaration: file, range, normalized block hash and the repository's HEAD.
fn item_source(
    repo: &str,
    dir: &Path,
    item: &Item,
    lines_cache: &mut HashMap<PathBuf, Vec<String>>,
    commits: &mut HashMap<String, Option<String>>,
) -> Source {
    let file = dir.join(&item.path);
    let lines = lines_cache.entry(file.clone()).or_insert_with(|| {
        read_text(&file)
            .map(|t| t.lines().map(String::from).collect())
            .unwrap_or_default()
    });
    let [start, end] = item.lines;
    let from = (start as usize).saturating_sub(1).min(lines.len());
    let to = (end as usize).min(lines.len()).max(from);
    let mut s = code_source(repo, Some(item.path.clone()));
    s.lines = Some([start, end]);
    s.hash = Some(sources::block_hash(&lines[from..to]));
    s.commit = commits
        .entry(repo.to_string())
        .or_insert_with(|| sources::git_head(dir))
        .clone();
    s
}

fn signature(s: &Source) -> String {
    format!("{:?}|{:?}", s.key(), s.hash)
}

fn same_set(a: &[Source], b: &[Source], ignore_lines: bool) -> bool {
    let norm = |list: &[Source]| {
        let mut v: Vec<String> = list
            .iter()
            .map(|s| {
                let mut s = s.clone();
                if ignore_lines {
                    s.lines = None;
                }
                signature(&s)
            })
            .collect();
        v.sort();
        v
    };
    norm(a) == norm(b)
}

/// Replaces the `repo`'s code sources by `new`, reusing the unchanged ones (commit preserved).
/// Returns (sources, content changed, relocated). Same file and hash on other lines → relocated.
fn reconcile(current: &[Source], new: &[Source], repo: &str) -> (Vec<Source>, bool, bool) {
    let is_repo = |s: &Source| s.kind == SourceKind::Code && s.repo.as_deref() == Some(repo);
    let of_repo: Vec<&Source> = current.iter().filter(|s| is_repo(s)).collect();
    let others: Vec<Source> = current.iter().filter(|s| !is_repo(s)).cloned().collect();
    let mut free: Vec<&Source> = of_repo.clone();
    let (mut result, mut changed, mut relocated) = (Vec::new(), false, false);
    for n in new {
        if let Some(pos) = free.iter().position(|f| signature(f) == signature(n)) {
            result.push(free.remove(pos).clone());
            continue;
        }
        if let Some(pos) = free.iter().position(|f| f.path == n.path && f.hash == n.hash) {
            let mut moved = free.remove(pos).clone();
            moved.lines = n.lines;
            if n.commit.is_some() {
                moved.commit = n.commit.clone();
            }
            result.push(moved);
            relocated = true;
            continue;
        }
        result.push(n.clone());
        changed = true;
    }
    if !free.is_empty() {
        changed = true;
    }
    let owned: Vec<Source> = of_repo.into_iter().cloned().collect();
    if !changed && !relocated && same_set(&owned, &result, false) {
        return (current.to_vec(), false, false);
    }
    result.sort_by(|a, b| {
        (a.repo.clone().unwrap_or_default(), a.path.clone().unwrap_or_default(), a.lines)
            .cmp(&(b.repo.clone().unwrap_or_default(), b.path.clone().unwrap_or_default(), b.lines))
    });
    let mut all = others;
    all.extend(result);
    (all, changed, relocated)
}

// ------------------------------------------------------------------ writing into the graph

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max.saturating_sub(1)).collect();
    let head = cut.rsplit_once(' ').map_or(cut.as_str(), |(h, _)| h);
    format!("{}…", head.trim_end_matches([',', ';', ':']))
}

fn label_of(kind: &str) -> Option<&'static str> {
    LABELS.iter().find(|(k, _)| *k == kind).map(|(_, l)| *l)
}

fn local_part(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, rest)| rest)
}

/// Node summary: the extractor's text plus the services linked by the active extracted edges.
fn summary_with_services(base: &str, target: &str, edges: &[Edge], max: usize) -> String {
    let mut groups: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for e in edges {
        if e.to == target && e.extracted && e.cycle.status != Status::Obsolete && label_of(&e.kind).is_some() {
            groups.entry(e.kind.as_str()).or_default().push(local_part(&e.from));
        }
    }
    let mut parts = vec![base.to_string()];
    for (kind, label) in LABELS {
        if let Some(list) = groups.get_mut(kind) {
            list.sort_unstable();
            parts.push(format!("{label}: {}.", list.join(", ")));
        }
    }
    truncate(&parts.join(" "), max)
}

/// Part of the summary the extractor wrote (before "Publicado por: …" and the like).
fn base_summary(summary: &str) -> String {
    let cut = LABELS
        .iter()
        .filter_map(|(_, l)| summary.find(&format!(" {l}:")))
        .min();
    cut.map_or(summary, |i| &summary[..i]).to_string()
}

#[derive(Default)]
struct RepoReport {
    items: usize,
    created: Vec<String>,
    updated: Vec<String>,
    relocated: Vec<String>,
    obsolete: Vec<String>,
    deferred: Vec<String>,
    suspect: Vec<String>,
    edges: Vec<String>,
    uninterpreted: Vec<Value>,
    missing: Vec<String>,
}

impl RepoReport {
    fn json(mut self) -> Value {
        for l in [&mut self.updated, &mut self.relocated, &mut self.obsolete, &mut self.deferred, &mut self.suspect] {
            l.sort();
            l.dedup();
        }
        self.missing.sort();
        json!({
            "items": self.items,
            "created": self.created,
            "updated": self.updated,
            "relocated": self.relocated,
            "obsolete": self.obsolete,
            "obsolescenceDeferred": self.deferred,
            "suspect": self.suspect,
            "edges": self.edges,
            "uninterpreted": self.uninterpreted,
            "missingDependencies": self.missing,
        })
    }
}

/// What one repository's extractors produced.
struct RepoRun {
    cfg: RepoCfg,
    dir: PathBuf,
    items: Vec<Item>,
    uninterpreted: Vec<Uninterpreted>,
    /// dependency → directory not found.
    missing: BTreeMap<String, String>,
    /// extractor → reason it cannot state that an item vanished.
    uncertain: BTreeMap<String, String>,
}

fn string_list(map: Option<&serde_json::Map<String, Value>>, key: &str) -> Vec<String> {
    map.and_then(|m| m.get(key))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
        .unwrap_or_default()
}

fn run_extractors(root: &Path, config: &Config, cfg: &RepoCfg, cache: &mut Cache) -> RepoRun {
    let dir = repo_dir(root, &cfg.repo);
    let (mut items, mut uninterpreted) = (Vec::new(), Vec::new());
    let (mut missing, mut uncertain) = (BTreeMap::new(), BTreeMap::new());
    for name in &cfg.extractors {
        let own = config.options.get(name);
        let mut options = ExtractorOptions {
            repo: cfg.repo.clone(),
            ignore: cfg.ignore.clone(),
            ignore_routes: string_list(own, "ignorarRotas"),
            files: string_list(own, "arquivos"),
            constants_dirs: Vec::new(),
            constant_pattern: own
                .and_then(|m| m.get("padraoConstante"))
                .and_then(Value::as_str)
                .map(String::from),
        };
        let mut lacking = Vec::new();
        for r in string_list(own, "constantesDe") {
            if r == cfg.repo {
                continue;
            }
            let d = repo_dir(root, &r);
            if d.is_dir() {
                options.constants_dirs.push(d);
            } else {
                missing.insert(r.clone(), d.display().to_string());
                lacking.push(r);
            }
        }
        let Extracted { items: i, uninterpreted: n } = match name.as_str() {
            ROUTES_GO => go_routes::extract(&dir, &options, cache),
            SQL_MIGRATIONS => sql_migrations::extract(&dir, &options, cache),
            _ => kafka_topics::extract(&dir, &options, cache),
        };
        items.extend(i);
        let count = n.len();
        uninterpreted.extend(n);
        if !lacking.is_empty() {
            uncertain.insert(
                name.clone(),
                format!("a dependência {} (constantesDe) não está no disco", lacking.join(", ")),
            );
        } else if count > 0 {
            uncertain.insert(
                name.clone(),
                format!("o extrator {name} não interpretou {count} item(ns) neste repositório"),
            );
        }
    }
    RepoRun { cfg: cfg.clone(), dir, items, uninterpreted, missing, uncertain }
}

struct Merge<'a> {
    ctx: &'a Ctx<'a>,
    schema: &'a Schema,
    actor_note: &'a str,
    nodes: HashMap<String, usize>,
    edges: HashMap<String, usize>,
    lines: HashMap<PathBuf, Vec<String>>,
    commits: HashMap<String, Option<String>>,
    created: HashSet<String>,
    repos_config: HashSet<String>,
}

impl Merge<'_> {
    fn touch_node(&self, g: &mut Graph, i: usize) {
        ops::touch(&mut g.nodes[i].provenance, self.ctx);
    }

    fn touch_edge(&self, g: &mut Graph, i: usize) {
        ops::touch(&mut g.edges[i].provenance, self.ctx);
    }

    fn revalidate_node(&self, g: &mut Graph, i: usize, result: ReviewResult, note: &str) {
        let n = &mut g.nodes[i];
        lifecycle::revalidate(&mut n.cycle, result, self.schema, self.ctx.now, &self.ctx.actor, Some(note));
        ops::touch(&mut n.provenance, self.ctx);
    }

    fn revalidate_edge(&self, g: &mut Graph, i: usize, result: ReviewResult, note: &str) {
        let e = &mut g.edges[i];
        lifecycle::revalidate(&mut e.cycle, result, self.schema, self.ctx.now, &self.ctx.actor, Some(note));
        ops::touch(&mut e.provenance, self.ctx);
    }

    /// Marks suspect (the agent revalidates on read) without touching what is already so.
    fn suspect_cycle(&self, cycle: &mut kg_core::model::Cycle, divergence: String) -> bool {
        if cycle.status == Status::Suspect && cycle.divergences == [divergence.clone()] {
            return false;
        }
        lifecycle::mark_suspect(cycle, vec![divergence], self.ctx.now)
    }

    fn suspect_node(&self, g: &mut Graph, i: usize, divergence: String) {
        if self.suspect_cycle(&mut g.nodes[i].cycle, divergence) {
            self.touch_node(g, i);
        }
    }

    fn suspect_edge(&self, g: &mut Graph, i: usize, divergence: String) {
        if self.suspect_cycle(&mut g.edges[i].cycle, divergence) {
            self.touch_edge(g, i);
        }
    }

    /// Copies the owner's domain and its origin (so the "inferred counts half" discount carries over).
    fn inherit_domain(node: &mut Node, owner_domain: &Option<String>, owner_origin: Option<DomainOrigin>) -> bool {
        let before = (node.domain.clone(), node.domain_origin);
        node.domain = owner_domain.clone();
        node.domain_origin = owner_origin;
        before != (node.domain.clone(), node.domain_origin)
    }

    /// Domain of an extracted node = the owner service's (publisher before consumer or declarer).
    fn adjust_domain(&self, g: &mut Graph, i: usize) -> bool {
        let id = g.nodes[i].id.clone();
        let mut owners: HashMap<&str, Vec<&str>> = HashMap::new();
        for e in &g.edges {
            if e.to == id && e.extracted && e.cycle.status != Status::Obsolete {
                owners.entry(e.kind.as_str()).or_default().push(e.from.as_str());
            }
        }
        let mut found = None;
        'search: for kind in DOMAIN_PRIORITY {
            let mut list = owners.get(kind).cloned().unwrap_or_default();
            list.sort_unstable();
            for from in list {
                if let Some(&j) = self.nodes.get(from) {
                    let o = &g.nodes[j];
                    if o.domain.as_deref().is_some_and(|d| !d.is_empty()) {
                        found = Some((o.domain.clone(), o.domain_origin));
                        break 'search;
                    }
                }
            }
        }
        match found {
            Some((d, origin)) => Self::inherit_domain(&mut g.nodes[i], &d, origin),
            None => false,
        }
    }

    fn uninterpreted(item: &Item, reason: String) -> Value {
        serde_json::to_value(Uninterpreted {
            extractor: item.extractor.clone(),
            file: item.path.clone(),
            line: item.lines[0],
            snippet: item.title.clone(),
            reason,
        })
        .unwrap_or(Value::Null)
    }

    fn repo(&mut self, g: &mut Graph, run: &RepoRun, rep: &mut RepoReport) {
        let (repo, service_id) = (run.cfg.repo.as_str(), run.cfg.service.as_str());
        let max = self.schema.max_summary;
        let service_idx = self.nodes[service_id];
        let (service_domain, service_origin) = (g.nodes[service_idx].domain.clone(), g.nodes[service_idx].domain_origin);
        let mut by_key: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
        for it in &run.items {
            by_key.entry(it.key.as_str()).or_default().push(it);
        }
        // id → (title, summary, sources, status) before this run, to decide what changed
        let mut before: HashMap<String, (String, String, Vec<Source>, Status)> = HashMap::new();
        let mut touched: Vec<String> = Vec::new();
        let mut produced: HashSet<String> = HashSet::new();

        macro_rules! keep {
            ($i:expr) => {{
                let n = &g.nodes[$i];
                if !before.contains_key(&n.id) {
                    before.insert(n.id.clone(), (n.title.clone(), n.summary.clone(), n.sources.clone(), n.cycle.status));
                    touched.push(n.id.clone());
                }
            }};
        }

        for (key, group) in &by_key {
            let first = group[0];
            let mut seen = HashSet::new();
            let mut new_sources = Vec::new();
            for it in group {
                if seen.insert((it.path.clone(), it.lines)) {
                    new_sources.push(item_source(repo, &run.dir, it, &mut self.lines, &mut self.commits));
                }
            }
            let secret = group
                .iter()
                .flat_map(|it| [&it.title, &it.summary, &it.description])
                .any(|t| secrets::detect(t).is_some());
            if secret {
                rep.uninterpreted.push(Self::uninterpreted(first, "possível segredo no texto extraído".into()));
                continue;
            }
            match self.nodes.get(*key).copied() {
                None => {
                    let mut node = Node {
                        id: (*key).to_string(),
                        kind: first.kind.clone(),
                        title: first.title.clone(),
                        summary: truncate(&first.summary, max),
                        details: None,
                        tags: vec![TAG.to_string()],
                        sources: new_sources.clone(),
                        domain: None,
                        domain_origin: None,
                        aliases: Vec::new(),
                        alias_origin: BTreeMap::new(),
                        rejected_aliases: Vec::new(),
                        distinct_from: Vec::new(),
                        cycle: lifecycle::new_cycle(self.schema, self.ctx.now),
                        provenance: ops::new_provenance(self.ctx),
                        extra: BTreeMap::new(),
                    };
                    if service_domain.as_deref().is_some_and(|d| !d.is_empty()) {
                        Self::inherit_domain(&mut node, &service_domain, service_origin);
                    }
                    if let Err(e) = ops::validate_node_fields(&node, self.schema) {
                        rep.uninterpreted.push(Self::uninterpreted(first, format!("nó inválido: {e}")));
                        continue;
                    }
                    lifecycle::record_history(&mut node.cycle, self.schema, self.ctx.now, HistoryKind::Created, &self.ctx.actor, Some(NOTE));
                    g.nodes.push(node);
                    self.nodes.insert((*key).to_string(), g.nodes.len() - 1);
                    rep.created.push((*key).to_string());
                    self.created.insert((*key).to_string());
                }
                Some(i) if kg_core::tasks::is_extracted(&g.nodes[i]) => {
                    keep!(i);
                    let n = &mut g.nodes[i];
                    n.title = first.title.clone();
                    n.sources = reconcile(&n.sources, &new_sources, repo).0;
                    if n.domain.as_deref().is_none_or(str::is_empty) && service_domain.is_some() {
                        Self::inherit_domain(n, &service_domain, service_origin);
                    }
                }
                Some(i) => {
                    // agent node: only adds the source of a file it does not cite yet
                    let cited: HashSet<(Option<String>, Option<String>)> = g.nodes[i]
                        .sources
                        .iter()
                        .filter(|s| s.kind == SourceKind::Code)
                        .map(|s| (s.repo.clone(), s.path.clone()))
                        .collect();
                    let missing: Vec<Source> = new_sources
                        .iter()
                        .filter(|s| !cited.contains(&(Some(repo.to_string()), s.path.clone())))
                        .cloned()
                        .collect();
                    if !missing.is_empty() {
                        g.nodes[i].sources.extend(missing);
                        self.touch_node(g, i);
                        rep.updated.push((*key).to_string());
                    }
                }
            }

            // service → item edges, one per relation
            let mut relations: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
            for it in group {
                if let Some(r) = it.relation.as_deref() {
                    relations.entry(r).or_default().push(it);
                }
            }
            if relations.contains_key("related-to") && (relations.contains_key("publishes") || relations.contains_key("consumes")) {
                relations.remove("related-to"); // who publishes or consumes is already linked by use
            }
            for (relation, sub) in relations {
                let eid = kg_core::model::edge_id(service_id, relation, key);
                produced.insert(eid.clone());
                let edge_sources: Vec<Source> = new_sources
                    .iter()
                    .filter(|f| sub.iter().any(|it| Some(it.path.as_str()) == f.path.as_deref() && Some(it.lines) == f.lines))
                    .cloned()
                    .collect();
                let description = if sub.len() == 1 {
                    sub[0].description.clone()
                } else {
                    let d = &sub[0].description;
                    let stem = d.strip_suffix('.').unwrap_or(d);
                    format!("{stem} e em mais {} ponto(s).", sub.len() - 1)
                };
                match self.edges.get(&eid).copied() {
                    None => {
                        let mut e = Edge {
                            id: eid.clone(),
                            from: service_id.to_string(),
                            kind: relation.to_string(),
                            to: (*key).to_string(),
                            description,
                            proximity: PROXIMITY,
                            sources: edge_sources,
                            extracted: true,
                            cycle: lifecycle::new_cycle(self.schema, self.ctx.now),
                            provenance: ops::new_provenance(self.ctx),
                            extra: BTreeMap::new(),
                        };
                        lifecycle::record_history(&mut e.cycle, self.schema, self.ctx.now, HistoryKind::Created, &self.ctx.actor, Some(NOTE));
                        g.edges.push(e);
                        self.edges.insert(eid.clone(), g.edges.len() - 1);
                        rep.edges.push(eid);
                    }
                    Some(j) if g.edges[j].extracted => {
                        let (merged, changed, relocated) = reconcile(&g.edges[j].sources, &edge_sources, repo);
                        let reactivate = matches!(g.edges[j].cycle.status, Status::Obsolete | Status::Suspect);
                        g.edges[j].sources = merged;
                        if changed || reactivate || g.edges[j].description != description {
                            g.edges[j].description = description;
                            self.revalidate_edge(g, j, ReviewResult::Changed, NOTE);
                            rep.updated.push(eid);
                        } else if relocated {
                            self.touch_edge(g, j);
                            rep.relocated.push(eid);
                        }
                    }
                    Some(_) => {} // agent edge with the same id: untouched
                }
            }
        }

        // What vanished from this repository's code: only what belongs to an extractor active in it;
        // under uncertainty (uninterpreted items or missing dependency) suspect instead of obsolete.
        let active: HashSet<&str> = run.cfg.extractors.iter().map(String::as_str).collect();
        let mut deferred: HashSet<String> = HashSet::new();
        for j in 0..g.edges.len() {
            let e = &g.edges[j];
            if !(e.extracted && e.from == service_id && !produced.contains(&e.id) && e.cycle.status != Status::Obsolete) {
                continue;
            }
            let Some(ext) = extractor_of(&e.to).filter(|x| active.contains(x)) else { continue };
            let (eid, to) = (e.id.clone(), e.to.clone());
            if let Some(reason) = run.uncertain.get(ext) {
                self.suspect_edge(g, j, format!("{NOTE_VANISHED} em {repo}, mas {reason}; confira no código"));
                deferred.insert(eid.clone());
                rep.deferred.push(eid);
                continue;
            }
            self.revalidate_edge(g, j, ReviewResult::Invalid, NOTE_VANISHED);
            rep.obsolete.push(eid);
            if let Some(&i) = self.nodes.get(&to) {
                if kg_core::tasks::is_extracted(&g.nodes[i]) {
                    keep!(i);
                }
            }
        }
        for i in 0..g.nodes.len() {
            let n = &g.nodes[i];
            if by_key.contains_key(n.id.as_str()) || !kg_core::tasks::is_extracted(n) || n.cycle.status == Status::Obsolete {
                continue;
            }
            let of_repo = |s: &Source| s.kind == SourceKind::Code && s.repo.as_deref() == Some(repo);
            if !n.sources.iter().any(of_repo) {
                continue;
            }
            let Some(ext) = extractor_of(&n.id).filter(|x| active.contains(x)) else { continue };
            let remaining: Vec<Source> = n.sources.iter().filter(|s| !of_repo(s)).cloned().collect();
            let other_produces = remaining
                .iter()
                .any(|s| s.kind == SourceKind::Code && s.repo.as_ref().is_some_and(|r| self.repos_config.contains(r)));
            let id = n.id.clone();
            if let Some(reason) = run.uncertain.get(ext) {
                if !other_produces {
                    self.suspect_node(g, i, format!("{NOTE_VANISHED} em {repo}, mas {reason}; confira no código"));
                    deferred.insert(id.clone());
                    rep.deferred.push(id);
                }
                continue; // keeps this repository's sources until it is certain
            }
            keep!(i);
            if other_produces {
                g.nodes[i].sources = remaining; // another repository still produces it (revalidated below as changed)
                continue;
            }
            self.revalidate_node(g, i, ReviewResult::Invalid, NOTE_VANISHED);
            rep.obsolete.push(id.clone());
            for j in 0..g.edges.len() {
                let e = &g.edges[j];
                if (e.from != id && e.to != id) || e.cycle.status == Status::Obsolete {
                    continue;
                }
                let eid = e.id.clone();
                if e.extracted {
                    self.revalidate_edge(g, j, ReviewResult::Invalid, &format!("propagado de {id}"));
                    rep.obsolete.push(eid);
                } else {
                    // agent edge: neither obsoleted nor reactivated here; the agent revalidates
                    self.suspect_edge(g, j, format!("{NOTE_END}: {id}"));
                    rep.suspect.push(eid);
                }
            }
        }

        // summaries from the edges, and the decision about what changed
        let mut fresh: Vec<String> = self.created.iter().filter(|c| by_key.contains_key(c.as_str())).cloned().collect();
        fresh.sort();
        for key in fresh {
            let i = self.nodes[&key];
            let base = truncate(&by_key[key.as_str()][0].summary, max);
            g.nodes[i].summary = summary_with_services(&base, &key, &g.edges, max);
            self.adjust_domain(g, i);
        }
        for nid in touched {
            let i = self.nodes[&nid];
            let (title, summary, sources_before, status) = before.remove(&nid).expect("kept");
            if (g.nodes[i].cycle.status == Status::Obsolete && status != Status::Obsolete) || deferred.contains(&nid) {
                continue; // already recorded as obsolete or suspect
            }
            let created_now = self.created.contains(&nid);
            let domain_changed = self.adjust_domain(g, i) && !created_now;
            let base = match by_key.get(nid.as_str()) {
                Some(group) => truncate(&group[0].summary, max),
                None => base_summary(&g.nodes[i].summary),
            };
            g.nodes[i].summary = summary_with_services(&base, &nid, &g.edges, max);
            let n = &g.nodes[i];
            let changed = (n.title.as_str(), n.summary.as_str()) != (title.as_str(), summary.as_str())
                || matches!(status, Status::Obsolete | Status::Suspect);
            let content_sources = !same_set(&sources_before, &n.sources, true);
            if created_now {
                continue; // created in this same run (by another repository): not a review
            }
            if changed || content_sources {
                if let Err(e) = ops::validate_node_fields(&g.nodes[i], self.schema) {
                    rep.uninterpreted.push(json!({"extractor": "", "file": "", "line": 0, "snippet": nid, "reason": format!("nó inválido: {e}")}));
                    continue;
                }
                self.revalidate_node(g, i, ReviewResult::Changed, self.actor_note);
                rep.updated.push(nid);
                continue;
            }
            let same = same_set(&sources_before, &g.nodes[i].sources, false);
            if same {
                g.nodes[i].sources = sources_before; // same sources: keeps the stored order
            } else {
                rep.relocated.push(nid.clone());
            }
            if domain_changed {
                rep.updated.push(nid.clone()); // classification: does not revalidate, but records who changed
            }
            if domain_changed || !same {
                self.touch_node(g, i);
            }
        }
    }
}

// ------------------------------------------------------------------ entry points

fn state_age_days(state: &Value, now: Timestamp) -> Option<f64> {
    let last = time::parse(state.get("lastRun")?.as_str()?).ok()?;
    Some(((now - last).as_seconds_f64() / 86400.0 * 10.0).round() / 10.0)
}

impl Kg {
    async fn extraction_state(&self, project: &str) -> Result<Option<Value>> {
        let doc = self
            .store
            .get_document(project, STATE_KIND, STATE_ID)
            .await
            .map_err(store_error)?;
        Ok(doc.and_then(|d| serde_json::from_str(&d.body).ok()))
    }

    /// Runs the configured extraction and reports it. `repos` narrows to some of the configured
    /// repositories; with `simulate` nothing is written. A second run over unchanged code changes
    /// nothing (not even the last-run state).
    pub async fn extract(
        &self,
        project: &str,
        repos: &[String],
        simulate: bool,
        meta: &WriteMeta,
    ) -> Result<Value> {
        let schema = self.schema(project).await?;
        let Some(config) = parse_config(&schema)? else {
            return Ok(json!({
                "configured": false,
                "simulated": simulate,
                "repos": {},
                "ignored": [],
                "message": "a extração não está configurada neste projeto: o schema não tem 'extraction'; nada foi alterado",
                "hint": HINT_CONFIGURE,
            }));
        };
        let mut targets = config.repos.clone();
        if !repos.is_empty() {
            let known: BTreeSet<&str> = config.repos.iter().map(|r| r.repo.as_str()).collect();
            if let Some(unknown) = repos.iter().find(|r| !known.contains(r.as_str())) {
                return Err(KgError::new(
                    "EXTRACTION_UNKNOWN_REPO",
                    format!("repositório fora de extraction.repos: {unknown:?}"),
                )
                .at("repos")
                .hint(format!("Configurados: {}", known.into_iter().collect::<Vec<_>>().join(", "))));
            }
            targets.retain(|r| repos.contains(&r.repo));
        }
        let root = self.root(project).await?;
        let (preview, _) = self.graph(project).await?;
        let mut ignored: Vec<Value> = Vec::new();
        let mut runnable = Vec::new();
        for cfg in targets {
            let dir = repo_dir(&root, &cfg.repo);
            if !preview.nodes.iter().any(|n| n.id == cfg.service) {
                ignored.push(json!({"repo": cfg.repo, "reason": format!("sem o nó {} no grafo; crie o serviço (kg_add_node) antes de extrair", cfg.service)}));
            } else if !dir.is_dir() {
                ignored.push(json!({"repo": cfg.repo, "reason": format!("diretório não encontrado: {}", dir.display())}));
            } else {
                runnable.push(cfg);
            }
        }
        let runs = {
            let (root, config) = (root.clone(), config.clone());
            tokio::task::spawn_blocking(move || {
                let mut cache = Cache::default();
                runnable
                    .iter()
                    .map(|cfg| run_extractors(&root, &config, cfg, &mut cache))
                    .collect::<Vec<_>>()
            })
            .await
            .map_err(|e| KgError::new("INTERNAL", format!("a extração falhou: {e}")))?
        };
        for run in &runs {
            for (dep, dir) in &run.missing {
                if !ignored.iter().any(|i| i["dependency"] == json!(dep)) {
                    ignored.push(json!({"repo": dep, "dependency": dep, "reason": format!("dependência (constantesDe) não encontrada: {dir}; tópicos que dependem dela ficam não interpretados e nada deles vira obsoleto")}));
                }
            }
        }
        let mut meta = meta.clone();
        if meta.by.as_deref().is_none_or(str::is_empty) {
            meta.by = Some(DEFAULT_BY.to_string());
        }
        let repos_config: HashSet<String> = config.repos.iter().map(|r| r.repo.clone()).collect();
        for attempt in 1..=MAX_ATTEMPTS {
            let (before, revision) = self.graph(project).await?;
            let mut graph = before.clone();
            let ctx = Ctx {
                schema: &schema,
                root: &root,
                now: time::now(),
                actor: meta.actor(),
                secret_confirmed: false,
            };
            let mut merge = Merge {
                ctx: &ctx,
                schema: &schema,
                actor_note: NOTE,
                nodes: graph.nodes.iter().enumerate().map(|(i, n)| (n.id.clone(), i)).collect(),
                edges: graph.edges.iter().enumerate().map(|(i, e)| (e.id.clone(), i)).collect(),
                lines: HashMap::new(),
                commits: HashMap::new(),
                created: HashSet::new(),
                repos_config: repos_config.clone(),
            };
            let mut reports: BTreeMap<String, Value> = BTreeMap::new();
            let mut totals: BTreeMap<&str, usize> = REPORT_KEYS.iter().map(|k| (*k, 0)).collect();
            let mut ignored_now = ignored.clone();
            for run in &runs {
                if !merge.nodes.contains_key(&run.cfg.service) {
                    ignored_now.push(json!({"repo": run.cfg.repo, "reason": format!("sem o nó {} no grafo", run.cfg.service)}));
                    continue;
                }
                let mut rep = RepoReport {
                    items: run.items.len(),
                    uninterpreted: run
                        .uninterpreted
                        .iter()
                        .filter_map(|u| serde_json::to_value(u).ok())
                        .collect(),
                    missing: run.missing.keys().cloned().collect(),
                    ..Default::default()
                };
                merge.repo(&mut graph, run, &mut rep);
                let json = rep.json();
                for k in REPORT_KEYS {
                    *totals.entry(k).or_default() += json[*k].as_array().map_or(0, Vec::len);
                }
                reports.insert(run.cfg.repo.clone(), json);
            }
            let mut report = json!({
                "configured": true,
                "simulated": simulate,
                "repos": reports,
                "ignored": ignored_now,
                "totals": totals,
                "lastRun": Value::Null,
            });
            report["totals"]["ignored"] = json!(ignored_now.len());
            if simulate {
                return Ok(report);
            }
            let mut cs = ChangeSet::between(&before, &graph);
            let mut state = self.extraction_state(project).await?;
            if cs.is_empty() && state.is_some() {
                report["lastRun"] = state
                    .as_ref()
                    .and_then(|s| s.get("lastRun").cloned())
                    .unwrap_or(Value::Null);
                return Ok(report);
            }
            let stamp = time::format(ctx.now);
            let doc = state.get_or_insert_with(|| json!({}));
            doc["lastRun"] = json!(stamp);
            let per_repo = doc["repos"].take();
            let mut per_repo = per_repo.as_object().cloned().unwrap_or_default();
            for r in report["repos"].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                per_repo.insert(r, json!(stamp));
            }
            doc["repos"] = Value::Object(per_repo);
            cs.put_documents.push(kg_core::DocumentWrite {
                kind: STATE_KIND.into(),
                id: STATE_ID.into(),
                content_type: "application/json".into(),
                body: serde_json::to_string_pretty(doc).unwrap_or_default(),
            });
            let journal = journal_for(&before, &cs, &meta, ctx.now);
            match self.store.commit(project, revision, &cs, &journal).await {
                Ok(_) => {
                    report["lastRun"] = json!(stamp);
                    return Ok(report);
                }
                Err(kg_store::StoreError::Conflict { .. }) if attempt < MAX_ATTEMPTS => {
                    tokio::task::yield_now().await;
                }
                Err(e) => return Err(store_error(e)),
            }
        }
        unreachable!("the last attempt returns")
    }

    /// Extraction state for the health report: configured, last run and the 30-day warning.
    pub async fn extraction_status(&self, project: &str) -> Result<Value> {
        let Ok(schema) = self.schema(project).await else {
            return Ok(json!({"configured": false, "lastRun": null, "daysSinceLast": null, "warning": null}));
        };
        let configured = schema
            .extra
            .get("extraction")
            .or_else(|| schema.extra.get("extracao"))
            .is_some_and(Value::is_object);
        let state = if configured { self.extraction_state(project).await? } else { None };
        let now = time::now();
        let last = state.as_ref().and_then(|s| s.get("lastRun").and_then(Value::as_str).map(String::from));
        let days = state.as_ref().and_then(|s| state_age_days(s, now));
        let warning = if configured && last.is_none() {
            Some("a extração estrutural nunca rodou neste projeto; rode kg_extract".to_string())
        } else if configured && days.is_some_and(|d| d > WARN_DAYS) {
            Some(format!(
                "a última extração estrutural tem {} dias (mais de {}); rode kg_extract",
                days.unwrap_or_default() as i64,
                WARN_DAYS as i64
            ))
        } else {
            None
        };
        Ok(json!({"configured": configured, "lastRun": last, "daysSinceLast": days, "warning": warning}))
    }
}
