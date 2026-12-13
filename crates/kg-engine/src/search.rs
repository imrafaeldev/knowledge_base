//! Unified search over nodes and canvases (port of `busca.py`): per-field BM25-style relevance,
//! stems (plural), typo tolerance, synonyms, aliases, highlighted snippets, matching canvas
//! sections, missing terms, filters and an optional semantic layer fused by reciprocal ranks.
//!
//! The index (`Corpus`) is built once per project revision and kept in memory (see [`IndexCache`]).

pub(crate) mod corpus;
pub(crate) mod ranking;
mod snippet;

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, LazyLock, Mutex, Weak};

use kg_core::lifecycle::{effective_status, is_expired};
use kg_core::time::{self, Timestamp};
use kg_core::{Graph, Node, Schema, Status, sources, text};
use kg_store::Store;
use serde::{Deserialize, Serialize};

pub use corpus::{CanvasSection, CanvasText};
use corpus::{Corpus, Doc, Item, SECTIONS_MAX};
use ranking::{QueryTerm, Scored, Scoring, round4, saturate, tfn};

use crate::extra::CANVAS_KIND;
use crate::semantic::{self, SemanticHit};
use crate::{Kg, Result, store_error};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchMode {
    #[default]
    #[serde(alias = "lexico")]
    Lexical,
    #[serde(alias = "hibrido")]
    Hybrid,
    Auto,
}

impl FromStr for SearchMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "lexical" | "lexico" => Ok(Self::Lexical),
            "hybrid" | "hibrido" => Ok(Self::Hybrid),
            "auto" => Ok(Self::Auto),
            _ => Err(format!(
                "unknown search mode {value:?}; use lexical, hybrid, or auto"
            )),
        }
    }
}

/// What a result is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchNature {
    #[serde(alias = "no")]
    Node,
    Canvas,
}

impl FromStr for SearchNature {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "node" | "no" => Ok(Self::Node),
            "canvas" => Ok(Self::Canvas),
            _ => Err(format!("unknown nature {value:?}; use node or canvas")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchOptions {
    pub limit: usize,
    pub types: Vec<String>,
    pub tags: Vec<String>,
    pub domains: Vec<String>,
    pub include_obsolete: bool,
    pub mode: SearchMode,
    /// Only these natures (empty: nodes and canvases). Canvases drop out when a node-only filter
    /// (`types`, `repos`, `statuses`, `domains`) is given.
    pub natures: Vec<SearchNature>,
    /// Repositories of the sources.
    pub repos: Vec<String>,
    /// Effective statuses (`active`, `expired`, `suspect`, `obsolete`; the legacy names work too).
    pub statuses: Vec<String>,
    /// Agents that wrote the item (creator, last updater, history).
    pub authors: Vec<String>,
    /// Task of the item. As in the legacy search, its tag joins `tags`: an item matches `tags` OR the task.
    pub task: Option<String>,
    /// Do not drop results that miss some terms; order by score × coverage and report the
    /// coverage of each (the briefing uses it).
    pub without_cutoff: bool,
    /// Reference instant (tests and simulations); default: now.
    #[serde(skip)]
    pub now: Option<Timestamp>,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            limit: 20,
            types: vec![],
            tags: vec![],
            domains: vec![],
            include_obsolete: false,
            mode: SearchMode::Lexical,
            natures: vec![],
            repos: vec![],
            statuses: vec![],
            authors: vec![],
            task: None,
            without_cutoff: false,
            now: None,
        }
    }
}

/// A canvas section that matched.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionHit {
    pub id: String,
    pub title: String,
    pub snippet: String,
    pub link: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub nature: SearchNature,
    pub id: String,
    /// Node type; `canvas` for canvases.
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub summary: String,
    /// Effective status of a node.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expired: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    pub score: f64,
    /// The best field's text with the matches wrapped in `«»`.
    pub snippet: String,
    pub snippet_field: String,
    pub link: String,
    /// Canvas state (`atual`, `desatualizado`…).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Nodes a canvas cites.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// Canvas sections that matched, best first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<SectionHit>,
    /// Terms covered (only without cutoff).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub similarity: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub associated_terms: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchReport {
    pub results: Vec<SearchHit>,
    pub warnings: Vec<String>,
    /// Query terms no candidate covers.
    pub missing_terms: Vec<String>,
    /// No result has every term.
    pub partial: bool,
    /// Matches before the limit.
    pub total: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n_terms: Option<usize>,
}

/// ASCII terms of two letters or more, deduplicated (used by gap detection).
pub fn terms(query: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in corpus::tokens(query) {
        if t.chars().count() >= 2 && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// Everything searchable about a node, normalized.
pub fn haystack(n: &Node) -> String {
    text::normalize(&format!(
        "{} {} {} {} {} {}",
        n.id,
        n.title,
        n.aliases.join(" "),
        n.tags.join(" "),
        n.summary,
        n.details.as_deref().unwrap_or("")
    ))
}

// ------------------------------------------------------------------ filters

/// Legacy node type names accepted by the type filter (data imported from the Python tool keeps
/// the Portuguese vocabulary in its history; callers may still use it).
fn legacy_kind(t: &str) -> &str {
    match t {
        "servico" => "service",
        "modulo" => "module",
        "arquivo" => "file",
        "conceito" => "concept",
        "regra-negocio" => "business-rule",
        "fluxo" => "flow",
        "evento" => "event",
        "tabela" => "table",
        "decisao" => "decision",
        "pesquisa" => "research",
        other => other,
    }
}

fn parse_status(s: &str) -> Option<Status> {
    Some(match s {
        "ativo" => Status::Active,
        "vencido" => Status::Expired,
        "suspeito" => Status::Suspect,
        "obsoleto" => Status::Obsolete,
        other => Status::parse(other)?,
    })
}

#[derive(Debug, Default)]
struct Filter {
    natures: Vec<SearchNature>,
    types: Vec<String>,
    tags: Vec<String>,
    repos: Vec<String>,
    statuses: Vec<Status>,
    status_requested: bool,
    domains: Vec<String>,
    authors: Vec<String>,
}

impl Filter {
    fn new(o: &SearchOptions) -> Self {
        let mut tags = o.tags.clone();
        if let Some(tag) = o.task.as_deref().and_then(text::task_tag) {
            // imported data keeps the legacy `tarefa-` form of the task tag
            let legacy = tag.replacen("task-", "tarefa-", 1);
            tags.extend([tag, legacy]);
        }
        Self {
            natures: o.natures.clone(),
            types: o
                .types
                .iter()
                .flat_map(|t| [t.clone(), legacy_kind(t).to_string()])
                .collect(),
            tags,
            repos: o.repos.clone(),
            statuses: o.statuses.iter().filter_map(|s| parse_status(s)).collect(),
            status_requested: !o.statuses.is_empty(),
            domains: o.domains.clone(),
            authors: o.authors.clone(),
        }
    }

    fn passes(&self, doc: &Doc, now: Timestamp) -> bool {
        let wanted = |nature| self.natures.is_empty() || self.natures.contains(&nature);
        match &doc.item {
            Item::Node(n) => wanted(SearchNature::Node) && self.node_passes(n, now),
            Item::Canvas(c) => {
                wanted(SearchNature::Canvas)
                    && self.types.is_empty()
                    && self.repos.is_empty()
                    && !self.status_requested
                    && self.domains.is_empty()
                    && (self.authors.is_empty()
                        || self.authors.iter().any(|a| c.authors.contains(a)))
                    && (self.tags.is_empty() || self.tags.iter().any(|t| c.tags.contains(t)))
            }
            Item::Section => false,
        }
    }

    fn node_passes(&self, n: &Node, now: Timestamp) -> bool {
        if self.status_requested && !self.statuses.contains(&effective_status(&n.cycle, now)) {
            return false;
        }
        if !self.types.is_empty() && !self.types.contains(&n.kind) {
            return false;
        }
        if !self.tags.is_empty() && !self.tags.iter().any(|t| n.tags.contains(t)) {
            return false;
        }
        if !self.repos.is_empty() {
            let repos = sources::repos(&n.sources);
            if !self.repos.iter().any(|r| repos.contains(r)) {
                return false;
            }
        }
        if !self.domains.is_empty() {
            let matches = |d: &String| match n.domain.as_deref() {
                Some(domain) => d == domain,
                None => d == "sem-dominio" || d == "no-domain",
            };
            if !self.domains.iter().any(matches) {
                return false;
            }
        }
        if !self.authors.is_empty() {
            let written = authors_of(n);
            if !self.authors.iter().any(|a| written.contains(a.as_str())) {
                return false;
            }
        }
        true
    }
}

/// Agents that wrote the node: creator, last updater and the history.
pub fn authors_of(n: &Node) -> HashSet<&str> {
    let mut out: HashSet<&str> = HashSet::new();
    out.insert(n.provenance.created_by.as_str());
    out.extend(n.provenance.updated_by.as_deref());
    out.extend(n.cycle.history.iter().filter_map(|h| h.by.as_deref()));
    out.retain(|a| !a.is_empty());
    out
}

// ------------------------------------------------------------------ selection

#[derive(Debug, Clone)]
struct Cand {
    doc: usize,
    coverage: usize,
    covered: Vec<usize>,
    score: f64,
    semantic: Option<usize>,
}

impl From<&Scored> for Cand {
    fn from(s: &Scored) -> Self {
        Self {
            doc: s.doc,
            coverage: s.coverage,
            covered: s.covered.clone(),
            score: s.score,
            semantic: None,
        }
    }
}

fn sections_of(corpus: &Corpus, doc: &Doc, terms: &[QueryTerm]) -> Vec<SectionHit> {
    if terms.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(usize, f64, usize)> = Vec::new();
    for (idx, s) in doc.sections.iter().enumerate() {
        let (mut covered, mut total) = (0usize, 0.0);
        for q in terms {
            let v = if q.expansion.is_empty() {
                0.0
            } else {
                tfn(corpus, s, &q.expansion)
            };
            if v > 0.0 {
                covered += 1;
                total += saturate(q.idf, v);
            }
        }
        if covered > 0 {
            found.push((covered, round4(total), idx));
        }
    }
    found.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.total_cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    found
        .into_iter()
        .take(SECTIONS_MAX)
        .map(|(_, _, idx)| {
            let s = &doc.sections[idx];
            let (snippet, _) = snippet::of(s, terms);
            SectionHit {
                id: s.id.clone(),
                title: s.texts[0].clone(),
                snippet,
                link: format!("#c={}&secao={}", doc.id, s.id),
            }
        })
        .collect()
}

fn hit(corpus: &Corpus, c: &Cand, terms: &[QueryTerm], now: Timestamp) -> SearchHit {
    let doc = &corpus.docs[c.doc];
    let (snippet, field) = snippet::of(doc, terms);
    let snippet_field = doc.kind.fields()[field].to_string();
    let mut hit = SearchHit {
        nature: SearchNature::Node,
        id: doc.id.clone(),
        kind: String::new(),
        title: String::new(),
        summary: String::new(),
        status: None,
        expired: None,
        level: None,
        domain: None,
        score: c.score,
        snippet,
        snippet_field,
        link: String::new(),
        state: None,
        tags: Vec::new(),
        nodes: Vec::new(),
        sections: Vec::new(),
        coverage: None,
        reason: None,
        similarity: None,
        associated_terms: Vec::new(),
    };
    match &doc.item {
        Item::Node(n) => {
            hit.kind = n.kind.clone();
            hit.title = n.title.clone();
            hit.summary = n.summary.clone();
            hit.status = Some(effective_status(&n.cycle, now));
            hit.expired = Some(is_expired(&n.cycle, now));
            hit.level = Some(n.cycle.level);
            hit.domain = n.domain.clone();
            hit.link = format!("#sel={}", n.id);
        }
        Item::Canvas(cv) => {
            hit.nature = SearchNature::Canvas;
            hit.kind = "canvas".into();
            hit.title = cv.title.clone();
            hit.summary = cv.description.clone();
            hit.link = format!("#c={}", cv.id);
            hit.state = Some(cv.state.clone());
            hit.tags = cv.tags.clone();
            hit.nodes = cv.nodes.clone();
            hit.sections = sections_of(corpus, doc, terms);
        }
        Item::Section => unreachable!("sections are never candidates"),
    }
    hit
}

/// Applies the filters, the rule "every term first, partial ones when none has them all" and the
/// ordering; builds the envelope. With `semantic`, results found only by it join the lexical ones
/// and the order is the reciprocal-rank fusion of both.
fn select(
    corpus: &Corpus,
    scoring: &Scoring,
    o: &SearchOptions,
    now: Timestamp,
    semantic: Option<&[SemanticHit]>,
    indices: Option<&mut Vec<usize>>,
) -> SearchReport {
    let filter = Filter::new(o);
    let terms = &scoring.terms;
    let nq = terms.len();
    let mut cands: Vec<Cand> = scoring
        .candidates
        .iter()
        .filter(|s| filter.passes(&corpus.docs[s.doc], now))
        .map(Cand::from)
        .collect();
    let max_cov = cands.iter().map(|c| c.coverage).max().unwrap_or(0);
    let semantic = semantic.filter(|s| !s.is_empty());
    if nq > 0 && max_cov == nq && !o.without_cutoff && semantic.is_none() {
        cands.retain(|c| c.coverage == nq);
    }
    let covered: HashSet<usize> = cands
        .iter()
        .flat_map(|c| c.covered.iter().copied())
        .collect();
    if let Some(sem) = semantic {
        let mut by_id: HashMap<&str, usize> = HashMap::new();
        for (i, d) in corpus.docs.iter().enumerate() {
            by_id.insert(d.id.as_str(), i);
        }
        let mut have: HashMap<usize, usize> =
            cands.iter().enumerate().map(|(i, c)| (c.doc, i)).collect();
        for (k, s) in sem.iter().enumerate() {
            let Some(&di) = by_id.get(s.id.as_str()) else {
                continue;
            };
            if let Some(&ci) = have.get(&di) {
                cands[ci].semantic = Some(k);
            } else if filter.passes(&corpus.docs[di], now) {
                have.insert(di, cands.len());
                cands.push(Cand {
                    doc: di,
                    coverage: 0,
                    covered: Vec::new(),
                    score: 0.0,
                    semantic: Some(k),
                });
            }
        }
    }
    let id_of = |c: &Cand| &corpus.docs[c.doc].id;
    let level_of = |c: &Cand| corpus.docs[c.doc].level;
    if o.without_cutoff && nq > 0 {
        let eff = |c: &Cand| c.score * c.coverage as f64 / nq as f64;
        cands.sort_by(|a, b| {
            eff(b)
                .total_cmp(&eff(a))
                .then_with(|| level_of(b).cmp(&level_of(a)))
                .then_with(|| id_of(a).cmp(id_of(b)))
        });
    } else if semantic.is_some() {
        let mut lexical: Vec<&Cand> = cands.iter().collect();
        lexical.sort_by(|a, b| {
            b.coverage
                .cmp(&a.coverage)
                .then_with(|| b.score.total_cmp(&a.score))
                .then_with(|| level_of(b).cmp(&level_of(a)))
                .then_with(|| id_of(a).cmp(id_of(b)))
        });
        let position: HashMap<usize, usize> = lexical
            .iter()
            .enumerate()
            .map(|(i, c)| (c.doc, i))
            .collect();
        let rrf = |c: &Cand| {
            let mut s = 1.0 / (60 + position[&c.doc] + 1) as f64;
            if let Some(k) = c.semantic {
                s += 1.0 / (60 + k + 1) as f64;
            }
            s
        };
        let mut ranked: Vec<(f64, Cand)> = cands.drain(..).map(|c| (rrf(&c), c)).collect();
        ranked.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| id_of(&a.1).cmp(id_of(&b.1)))
        });
        cands = ranked.into_iter().map(|(_, c)| c).collect();
    } else {
        cands.sort_by(|a, b| {
            b.coverage
                .cmp(&a.coverage)
                .then_with(|| b.score.total_cmp(&a.score))
                .then_with(|| level_of(b).cmp(&level_of(a)))
                .then_with(|| id_of(a).cmp(id_of(b)))
        });
    }
    let total = cands.len();
    if let Some(indices) = indices {
        indices.extend(cands.iter().map(|c| c.doc));
        cands.clear();
    }
    cands.truncate(o.limit.max(1));
    let mut results: Vec<SearchHit> = cands.iter().map(|c| hit(corpus, c, terms, now)).collect();
    for (r, c) in results.iter_mut().zip(&cands) {
        if o.without_cutoff {
            r.coverage = Some(c.coverage);
        }
        if let Some(sem) = semantic {
            r.reason = Some(if c.coverage > 0 { "both" } else { "semantic" }.into());
            if let Some(s) = c.semantic.map(|k| &sem[k]) {
                r.similarity = Some(s.similarity);
                r.associated_terms = s.associated_terms.clone();
            }
        }
    }
    SearchReport {
        results,
        warnings: Vec::new(),
        missing_terms: terms
            .iter()
            .enumerate()
            .filter(|(j, _)| !covered.contains(j))
            .map(|(_, q)| q.term.clone())
            .collect(),
        partial: nq > 0 && max_cov < nq,
        total,
        n_terms: o.without_cutoff.then_some(nq),
    }
}

/// Searches a built corpus: lexical ranking, then the semantic layer when the mode asks for it.
pub(crate) async fn run(
    corpus: &Corpus,
    query: &str,
    o: &SearchOptions,
    now: Timestamp,
    provider: Option<&semantic::Provider>,
    cache_path: &Path,
) -> SearchReport {
    let scoring = ranking::score(corpus, query);
    let mut report = select(corpus, &scoring, o, now, None, None);
    if o.mode == SearchMode::Lexical || o.without_cutoff {
        return report;
    }
    if o.mode == SearchMode::Auto && !(report.partial || !report.missing_terms.is_empty()) {
        return report;
    }
    let mut warnings = Vec::new();
    let ranked = semantic::rank(
        corpus,
        &scoring.terms,
        query,
        cache_path,
        provider,
        &mut warnings,
    )
    .await;
    if !ranked.is_empty() {
        report = select(corpus, &scoring, o, now, Some(&ranked), None);
    }
    report.warnings = warnings;
    report
}

/// Whether the corpus has to keep obsolete items for these options.
fn wants_obsolete(o: &SearchOptions) -> bool {
    o.include_obsolete
        || o.statuses
            .iter()
            .any(|s| parse_status(s) == Some(Status::Obsolete))
}

/// Nodes only, lexical, no canvases: for callers that have a graph at hand and nothing else.
pub fn search(
    g: &Graph,
    schema: &Schema,
    query: &str,
    o: &SearchOptions,
    now: Timestamp,
) -> Vec<SearchHit> {
    let corpus = Corpus::build(&g.nodes, &g.edges, &[], &schema.synonyms, wants_obsolete(o));
    let scoring = ranking::score(&corpus, query);
    let options = SearchOptions {
        natures: vec![SearchNature::Node],
        mode: SearchMode::Lexical,
        ..o.clone()
    };
    select(&corpus, &scoring, &options, now, None, None).results
}

/// Search over a graph and canvas texts at hand (tests, tools): one throwaway corpus.
pub async fn search_texts(
    g: &Graph,
    schema: &Schema,
    canvases: &[CanvasText],
    query: &str,
    o: &SearchOptions,
    project: &str,
) -> SearchReport {
    let corpus = Corpus::build(
        &g.nodes,
        &g.edges,
        canvases,
        &schema.synonyms,
        wants_obsolete(o),
    );
    let provider = semantic::provider_from_env();
    let model = provider
        .as_ref()
        .map(semantic::provider_model)
        .unwrap_or("padrao");
    let path = semantic::cache_file(project, model);
    run(
        &corpus,
        query,
        o,
        o.now.unwrap_or_else(time::now),
        provider.as_ref(),
        &path,
    )
    .await
}

// ------------------------------------------------------------------ the index in memory

/// Index key: what the corpus is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct IndexKey {
    project: String,
    revision: i64,
    include_obsolete: bool,
    generation: i64,
}

struct IndexEntry {
    store: Weak<dyn Store>,
    key: IndexKey,
    corpus: Arc<Corpus>,
    weight: usize,
}

/// The last corpora, least recently used first. An entry belongs to one store (by identity) and
/// goes away with it.
struct IndexCache {
    entries: Vec<IndexEntry>,
}

const INDEX_CACHE_SIZE: usize = 6;
static INDEX_BUDGET: LazyLock<usize> = LazyLock::new(|| {
    std::env::var("KG_SEARCH_CACHE_MIB").ok().and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(512).saturating_mul(1024 * 1024)
});

// Approximate the dominant allocations: text, term maps, and nested sections.
fn index_weight(doc: &Doc) -> usize {
    let texts: usize = doc.texts.iter().map(String::capacity).sum();
    let terms: usize = doc
        .counts
        .iter()
        .map(|field| {
            field.map.capacity() * std::mem::size_of::<(String, u32)>()
                + field.map.keys().map(String::capacity).sum::<usize>()
        })
        .sum();
    std::mem::size_of::<Doc>()
        + texts * 2
        + terms
        + doc.sections.iter().map(index_weight).sum::<usize>()
}

static INDEX_CACHE: LazyLock<Mutex<IndexCache>> = LazyLock::new(|| {
    Mutex::new(IndexCache {
        entries: Vec::new(),
    })
});

impl IndexCache {
    fn get(&mut self, store: &Arc<dyn Store>, key: &IndexKey) -> Option<Arc<Corpus>> {
        self.entries.retain(|e| e.store.strong_count() > 0);
        let weak = Arc::downgrade(store);
        let at = self
            .entries
            .iter()
            .position(|e| Weak::ptr_eq(&e.store, &weak) && e.key == *key)?;
        let entry = self.entries.remove(at);
        let corpus = entry.corpus.clone();
        self.entries.push(entry);
        Some(corpus)
    }

    fn put(&mut self, store: &Arc<dyn Store>, key: IndexKey, corpus: Arc<Corpus>, weight: usize) {
        let weak = Arc::downgrade(store);
        // an older revision of the same index is useless now
        self.entries.retain(|e| {
            !(Weak::ptr_eq(&e.store, &weak)
                && e.key.project == key.project
                && e.key.include_obsolete == key.include_obsolete)
        });
        if weight > *INDEX_BUDGET {
            return;
        }
        self.entries.push(IndexEntry {
            weight,
            store: weak,
            key,
            corpus,
        });
        while self.entries.len() > INDEX_CACHE_SIZE
            || self.entries.iter().map(|e| e.weight).sum::<usize>() > *INDEX_BUDGET
        {
            self.entries.remove(0);
        }
    }
}

fn canvas_name(id: &str) -> Option<&str> {
    let name = id.strip_prefix("canvas/")?.strip_suffix(".json")?;
    (!name.contains('/') && !name.starts_with('.')).then_some(name)
}

// Bounded lock striping keeps concurrent cold requests from building the same index twice.
static BUILD_LOCKS: LazyLock<[tokio::sync::Mutex<()>; 32]> =
    LazyLock::new(|| std::array::from_fn(|_| tokio::sync::Mutex::new(())));
static HASHER: LazyLock<RandomState> = LazyLock::new(RandomState::new);

impl Kg {
    pub(crate) async fn search_corpus(
        &self,
        project: &str,
        include_obsolete: bool,
    ) -> Result<Arc<Corpus>> {
        let stripe = HASHER.hash_one(project) as usize % BUILD_LOCKS.len();
        for _ in 0..3 {
            let version = self
                .store
                .read_version(project)
                .await
                .map_err(store_error)?;
            let key = IndexKey {
                project: project.to_owned(),
                revision: version.0,
                generation: version.1,
                include_obsolete,
            };
            let lookup = || {
                INDEX_CACHE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&self.store, &key)
            };
            if let Some(found) = lookup() {
                return Ok(found);
            }
            let _guard = BUILD_LOCKS[stripe].lock().await;
            if let Some(found) = lookup() {
                tracing::debug!(project, "search index hit");
                return Ok(found);
            }
            let (schema, (graph, revision), documents) =
                tokio::try_join!(self.schema(project), self.evidence_graph(project), async {
                    self.store
                        .current_documents(project, CANVAS_KIND)
                        .await
                        .map_err(store_error)
                },)?;
            if revision != version.0
                || self
                    .store
                    .read_version(project)
                    .await
                    .map_err(store_error)?
                    != version
            {
                continue;
            }
            let documents = documents.into_iter().filter_map(|doc| {
                canvas_name(&doc.meta.id).map(|name| (name.to_owned(), doc.body))
            });
            let canvases: Vec<CanvasText> = documents
                .filter_map(|(name, body)| {
                    let doc: serde_json::Value = serde_json::from_str(&body).ok()?;
                    CanvasText::from_document(&doc, &name)
                })
                .collect();
            let mut corpus = Corpus::build(
                &graph.nodes,
                &graph.edges,
                &canvases,
                &schema.synonyms,
                include_obsolete,
            );
            corpus.edges = graph.edges;
            corpus.domains = serde_json::json!(schema.domains);
            let weight = corpus.docs.iter().map(index_weight).sum::<usize>()
                + corpus.edges.len() * std::mem::size_of::<kg_core::Edge>();
            let corpus = Arc::new(corpus);
            INDEX_CACHE.lock().unwrap_or_else(|e| e.into_inner()).put(
                &self.store,
                key,
                corpus.clone(),
                weight,
            );
            return Ok(corpus);
        }
        Err(kg_core::KgError::invalid(
            "project changed while building search index",
        ))
    }

    /// Unified search (nodes and canvases) with filters and the requested mode.
    pub(crate) async fn run_search(
        &self,
        project: &str,
        query: &str,
        o: &SearchOptions,
    ) -> Result<SearchReport> {
        let corpus = self.search_corpus(project, wants_obsolete(o)).await?;
        let provider = if o.mode == SearchMode::Lexical || o.without_cutoff {
            None
        } else {
            semantic::provider_from_env()
        };
        let model = provider
            .as_ref()
            .map(semantic::provider_model)
            .unwrap_or("padrao");
        let path = semantic::cache_file(project, model);
        Ok(run(
            &corpus,
            query,
            o,
            o.now.unwrap_or_else(time::now),
            provider.as_ref(),
            &path,
        )
        .await)
    }

    /// The viewer needs disjunctive facets and a small preview of its leading hit.
    pub async fn search_view(
        &self,
        project: &str,
        query: &str,
        o: &SearchOptions,
    ) -> Result<serde_json::Value> {
        use serde_json::json;
        let corpus = self.search_corpus(project, wants_obsolete(o)).await?;
        let now = o.now.unwrap_or_else(time::now);
        let scoring = ranking::score(&corpus, query);
        let mut report = select(&corpus, &scoring, o, now, None, None);
        let mut ranked = Vec::new();
        if o.mode == SearchMode::Hybrid
            || (o.mode == SearchMode::Auto && (report.partial || !report.missing_terms.is_empty()))
        {
            let provider = semantic::provider_from_env();
            let model = provider
                .as_ref()
                .map(semantic::provider_model)
                .unwrap_or("padrao");
            let mut warnings = Vec::new();
            ranked = semantic::rank(
                &corpus,
                &scoring.terms,
                query,
                &semantic::cache_file(project, model),
                provider.as_ref(),
                &mut warnings,
            )
            .await;
            if !ranked.is_empty() {
                report = select(&corpus, &scoring, o, now, Some(&ranked), None);
            }
            report.warnings = warnings;
        }
        let mut result = json!(report);
        result["domains"] = corpus.domains.clone();
        let mut facets = json!({});
        let mut shared = None;
        for facet in ["natureza", "tipos", "dominios", "status", "tarefa"] {
            let mut options = o.clone();
            match facet {
                "natureza" => options.natures.clear(),
                "tipos" => options.types.clear(),
                "dominios" => options.domains.clear(),
                "status" => options.statuses.clear(),
                _ => options.tags.clear(),
            }
            let same = options.natures == o.natures
                && options.types == o.types
                && options.domains == o.domains
                && options.statuses == o.statuses
                && options.tags == o.tags;
            let mut filtered = Vec::new();
            let indices = if same {
                shared.get_or_insert_with(|| {
                    let mut ids = Vec::new();
                    select(&corpus, &scoring, o, now, Some(&ranked), Some(&mut ids));
                    ids
                })
            } else {
                select(
                    &corpus,
                    &scoring,
                    &options,
                    now,
                    Some(&ranked),
                    Some(&mut filtered),
                );
                &mut filtered
            };
            let mut counts = HashMap::<String, usize>::new();
            for &idx in indices.iter() {
                let mut count = |key: &str| *counts.entry(key.to_owned()).or_default() += 1;
                let item = &corpus.docs[idx].item;
                if facet == "tarefa" {
                    let tags = match item {
                        Item::Node(n) => &n.tags,
                        Item::Canvas(c) => &c.tags,
                        _ => continue,
                    };
                    for task in tags
                        .iter()
                        .filter_map(|t| {
                            t.strip_prefix("task-")
                                .or_else(|| t.strip_prefix("tarefa-"))
                        })
                        .collect::<HashSet<_>>()
                    {
                        count(task);
                    }
                } else if let Item::Node(n) = item {
                    match facet {
                        "natureza" => count("node"),
                        "tipos" => count(&n.kind),
                        "dominios" => count(n.domain.as_deref().unwrap_or("sem-dominio")),
                        _ => count(
                            json!(effective_status(&n.cycle, now))
                                .as_str()
                                .unwrap_or_default(),
                        ),
                    }
                } else if facet == "natureza" {
                    count("canvas");
                }
            }
            facets[facet] = json!(counts);
        }
        result["facets"] = facets;
        if let Some(first) = report
            .results
            .first()
            .filter(|h| h.nature == SearchNature::Node && h.status == Some(Status::Active) && !query.trim().is_empty())
        {
            let mut nodes = HashMap::new();
            let mut references = Vec::new();
            for doc in &corpus.docs {
                match &doc.item {
                    Item::Node(n) => {
                        nodes.insert(n.id.as_str(), n);
                    }
                    Item::Canvas(c) if c.nodes.contains(&first.id) => {
                        references.push(json!({"id": c.id, "titulo": c.title}))
                    }
                    _ => {}
                }
            }
            let mut neighbors = corpus
                .edges
                .iter()
                .filter_map(|e| {
                    if effective_status(&e.cycle, now) != Status::Active {
                        return None;
                    }
                    let out = e.from == first.id;
                    if !out && e.to != first.id {
                        return None;
                    }
                    let id = if out { &e.to } else { &e.from };
                    let node = nodes.get(id.as_str())?;
                    (effective_status(&node.cycle, now) == Status::Active).then_some((e, node, out))
                })
                .collect::<Vec<_>>();
            neighbors.sort_by(|(a, n, _), (b, m, _)| {
                b.proximity.total_cmp(&a.proximity).then(n.id.cmp(&m.id))
            });
            result["neighbors"] = json!(neighbors.iter().take(6).map(|(e,n,out)| json!({
                "edge":{"id":e.id,"type":e.kind}, "node":{"id":n.id,"title":n.title},"out":out
            })).collect::<Vec<_>>());
            result["featuredNode"] = json!(nodes.get(first.id.as_str()));
            result["references"] = json!(references);
        }
        Ok(result)
    }

    /// Pre-computes the embedding vectors of every document (a no-op without a provider).
    pub(crate) async fn warm_vectors(&self, project: &str) -> Result<serde_json::Value> {
        let corpus = self.search_corpus(project, false).await?;
        Ok(semantic::warm(&corpus, project).await)
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[tokio::test]
    async fn search_index_tracks_document_and_schema_changes_without_graph_writes() {
        let store = kg_store::open("sqlite::memory:", Default::default())
            .await
            .unwrap();
        let mut schema = Schema::default();
        store.create_project("p", None, &schema).await.unwrap();
        let kg = Kg::new(store.clone());
        let (left, right) =
            tokio::join!(kg.search_corpus("p", false), kg.search_corpus("p", false));
        let first = left.unwrap();
        assert!(Arc::ptr_eq(&first, &right.unwrap()));
        let path = "canvas/example.json";
        for word in ["banana", "laranja"] {
            let body = serde_json::json!({"id":"example","titulo":word}).to_string();
            store
                .put_document("p", CANVAS_KIND, path, "application/json", &body)
                .await
                .unwrap();
            let view = kg
                .search_view("p", word, &SearchOptions::default())
                .await
                .unwrap();
            assert_eq!(view["facets"]["natureza"]["canvas"], 1);
            assert_eq!(view["results"][0]["title"], word);
        }
        let before = kg.search_corpus("p", false).await.unwrap();
        schema
            .synonyms
            .push(vec!["laranja".into(), "orange".into()]);
        store.put_schema("p", &schema).await.unwrap();
        assert!(!Arc::ptr_eq(
            &before,
            &kg.search_corpus("p", false).await.unwrap()
        ));
        store.delete_document("p", CANVAS_KIND, path).await.unwrap();
        assert!(kg.search_corpus("p", false).await.unwrap().docs.is_empty());
        assert_eq!(store.read_version("p").await.unwrap(), (0, 4));
    }
}
