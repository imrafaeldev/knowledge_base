//! The searchable corpus: nodes, canvases and canvas sections, tokenized and counted per field.
//!
//! Port of `corpus()`/`contar()` in the legacy `busca.py`: every text is normalized (NFKD without
//! marks, lowercase), split into `[a-z0-9]+` terms and each term is reduced to its stem; a field
//! keeps the stem counts and the total number of terms (its BM25 length).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

use kg_core::tasks::consolidated_into;
use kg_core::{Edge, Node, Status, canvas_dsl, text};
use serde_json::{Map, Value};

pub(crate) const B: f64 = 0.75;
pub(crate) const K1: f64 = 1.2;
pub(crate) const EXACT_BONUS: f64 = 1.5;
pub(crate) const CENTRALITY: f64 = 0.05;
pub(crate) const SNIPPET_LEN: usize = 160;
pub(crate) const SNIPPET_BEFORE: usize = 40;
pub(crate) const SECTIONS_MAX: usize = 3;
pub(crate) const EXPANSION_EXACT: f64 = 1.0;
pub(crate) const EXPANSION_SYNONYM: f64 = 0.8;
pub(crate) const EXPANSION_PREFIX: f64 = 0.6;
pub(crate) const EXPANSION_CORRECTION: f64 = 0.4;

/// What a document is: the field set and its weights depend on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Node,
    Canvas,
    Section,
}

const NODE_FIELDS: [&str; 7] = [
    "title", "aliases", "tags", "id", "summary", "details", "edges",
];
const NODE_WEIGHTS: [f64; 7] = [5.0, 5.0, 4.0, 3.0, 2.0, 1.0, 1.0];
/// Preference order of the snippet field (ties in the number of matched terms).
const NODE_SNIPPET: [usize; 6] = [4, 5, 6, 1, 0, 2];
const CANVAS_FIELDS: [&str; 4] = ["title", "tags", "description", "content"];
const CANVAS_WEIGHTS: [f64; 4] = [5.0, 4.0, 2.0, 1.0];
const CANVAS_SNIPPET: [usize; 4] = [2, 3, 0, 1];
const SECTION_FIELDS: [&str; 2] = ["title", "content"];
const SECTION_WEIGHTS: [f64; 2] = [3.0, 1.0];
const SECTION_SNIPPET: [usize; 2] = [1, 0];

impl Kind {
    pub(crate) fn fields(self) -> &'static [&'static str] {
        match self {
            Kind::Node => &NODE_FIELDS,
            Kind::Canvas => &CANVAS_FIELDS,
            Kind::Section => &SECTION_FIELDS,
        }
    }

    pub(crate) fn weights(self) -> &'static [f64] {
        match self {
            Kind::Node => &NODE_WEIGHTS,
            Kind::Canvas => &CANVAS_WEIGHTS,
            Kind::Section => &SECTION_WEIGHTS,
        }
    }

    pub(crate) fn snippet_order(self) -> &'static [usize] {
        match self {
            Kind::Node => &NODE_SNIPPET,
            Kind::Canvas => &CANVAS_SNIPPET,
            Kind::Section => &SECTION_SNIPPET,
        }
    }

    /// Field shown when no term matched anywhere.
    pub(crate) fn default_snippet(self) -> usize {
        match self {
            Kind::Node => 4,
            Kind::Canvas => 2,
            Kind::Section => 1,
        }
    }
}

/// Stem counts of one field and its length in terms.
#[derive(Debug, Clone, Default)]
pub(crate) struct Counts {
    pub map: HashMap<String, u32>,
    pub total: u32,
}

/// Lowercase ASCII alphanumeric runs of the normalized text.
pub(crate) fn tokens(value: &str) -> Vec<String> {
    let normalized = text::normalize(value);
    let mut out = Vec::new();
    let mut current = String::new();
    for c in normalized.chars() {
        if c.is_ascii_alphanumeric() {
            current.push(c);
        } else if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// The stems of the terms of `value`, in order (repeats kept).
pub(crate) fn stems(value: &str) -> Vec<String> {
    tokens(value).iter().map(|t| text::radical(t)).collect()
}

pub(crate) fn count(value: &str) -> Counts {
    let mut counts = Counts::default();
    for stem in stems(value) {
        *counts.map.entry(stem).or_default() += 1;
        counts.total += 1;
    }
    counts
}

/// A canvas as the search sees it (the legacy `canvas/textos.json` entry).
#[derive(Debug, Clone, Default)]
pub struct CanvasText {
    pub id: String,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub state: String,
    pub nodes: Vec<String>,
    /// Text outside the sections.
    pub text: String,
    pub sections: Vec<CanvasSection>,
    /// Agents that wrote it (`createdBy`, `updatedBy`, history).
    pub authors: BTreeSet<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CanvasSection {
    pub id: String,
    pub title: String,
    pub text: String,
}

/// Fields outside the readable text of a canvas.
const CANVAS_NON_TEXT: [&str; 8] = [
    "secoes",
    "titulo",
    "descricao",
    "tags",
    "nos",
    "tema",
    "apresentacao",
    "versao",
];

fn text_of(object: &Map<String, Value>, skip: &[&str]) -> String {
    let filtered: Map<String, Value> = object
        .iter()
        .filter(|(k, _)| !skip.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    canvas_dsl::texts(&Value::Object(filtered)).join(" ")
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

impl CanvasText {
    /// The searchable form of a canvas document; `fallback_id` when the document has no `id`.
    pub fn from_document(doc: &Value, fallback_id: &str) -> Option<Self> {
        let object = doc.as_object()?;
        let get = |key: &str| object.get(key).and_then(Value::as_str).unwrap_or_default();
        let sections = object
            .get("secoes")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_object)
                    .map(|s| CanvasSection {
                        id: s
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        title: s
                            .get("titulo")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        text: text_of(s, &["titulo"]),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut authors = BTreeSet::new();
        for key in ["criadoPor", "atualizadoPor"] {
            if let Some(name) = object
                .get(key)
                .and_then(Value::as_str)
                .filter(|n| !n.is_empty())
            {
                authors.insert(name.to_string());
            }
        }
        for entry in object
            .get("historico")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(name) = entry
                .get("por")
                .and_then(Value::as_str)
                .filter(|n| !n.is_empty())
            {
                authors.insert(name.to_string());
            }
        }
        Some(Self {
            id: object
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or(fallback_id)
                .to_string(),
            title: get("titulo").to_string(),
            description: get("descricao").to_string(),
            tags: strings(object.get("tags")),
            state: object
                .get("estado")
                .and_then(Value::as_str)
                .unwrap_or("atual")
                .to_string(),
            nodes: strings(object.get("nos")),
            text: text_of(object, &CANVAS_NON_TEXT),
            sections,
            authors,
        })
    }
}

/// What a document stands for.
#[derive(Debug, Clone)]
pub(crate) enum Item {
    Node(Box<Node>),
    Canvas(Box<CanvasText>),
    Section,
}

#[derive(Debug, Clone)]
pub(crate) struct Doc {
    pub kind: Kind,
    pub id: String,
    /// Original text of each field (for snippets).
    pub texts: Vec<String>,
    pub counts: Vec<Counts>,
    pub item: Item,
    /// Active relations of a node.
    pub degree: usize,
    pub level: u32,
    /// Stem sequences that make a query an exact match (title, slug, aliases).
    pub exact: Vec<Vec<String>>,
    pub sections: Vec<Doc>,
}

impl Doc {
    fn new(kind: Kind, id: String, texts: Vec<String>, item: Item) -> Self {
        let counts = texts.iter().map(|t| count(t)).collect();
        Self {
            kind,
            id,
            texts,
            counts,
            item,
            degree: 0,
            level: 0,
            exact: Vec::new(),
            sections: Vec::new(),
        }
    }

    /// Every field joined: what an embedding provider reads.
    pub(crate) fn embedding_text(&self) -> String {
        self.texts
            .iter()
            .filter(|t| !t.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub(crate) struct Corpus {
    pub docs: Vec<Doc>,
    pub edges: Vec<Edge>,
    pub domains: Value,
    /// Sorted stems of the whole corpus.
    pub vocab: Vec<String>,
    means: HashMap<(Kind, usize), f64>,
    /// stem → stems of its synonym groups.
    pub synonyms: HashMap<String, Vec<String>>,
    pub(crate) associations: OnceLock<crate::semantic::Associations>,
}

/// Obsolete, or absorbed by a task synthesis (`consolidatedInto`).
pub(crate) fn out_of_the_way(n: &Node) -> bool {
    n.cycle.status == Status::Obsolete || consolidated_into(n).is_some_and(|c| !c.is_empty())
}

fn synonym_map(groups: &[Vec<String>]) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, BTreeSet<String>> = HashMap::new();
    for group in groups {
        let mut members: Vec<String> = Vec::new();
        for term in group {
            let s = stems(term);
            if s.len() == 1 && !members.contains(&s[0]) {
                members.push(s[0].clone());
            }
        }
        for m in &members {
            map.entry(m.clone())
                .or_default()
                .extend(members.iter().filter(|x| *x != m).cloned());
        }
    }
    map.into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect()
}

impl Corpus {
    pub(crate) fn build(
        nodes: &[Node],
        edges: &[Edge],
        canvases: &[CanvasText],
        synonyms: &[Vec<String>],
        include_obsolete: bool,
    ) -> Self {
        let known: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        let mut descriptions: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut degree: HashMap<&str, usize> = HashMap::new();
        for e in edges {
            let obsolete = e.cycle.status == Status::Obsolete;
            for end in [e.from.as_str(), e.to.as_str()] {
                if !known.contains(end) {
                    continue;
                }
                if !obsolete {
                    *degree.entry(end).or_default() += 1;
                }
                if !obsolete || include_obsolete {
                    descriptions.entry(end).or_default().push(&e.description);
                }
            }
        }
        let mut docs = Vec::new();
        for n in nodes
            .iter()
            .filter(|n| include_obsolete || !out_of_the_way(n))
        {
            let texts = vec![
                n.title.clone(),
                n.aliases.join(" · "),
                n.tags.join(" "),
                n.id.clone(),
                n.summary.clone(),
                n.details.clone().unwrap_or_default(),
                descriptions
                    .get(n.id.as_str())
                    .map(|d| d.join(" · "))
                    .unwrap_or_default(),
            ];
            let mut doc = Doc::new(
                Kind::Node,
                n.id.clone(),
                texts,
                Item::Node(Box::new(n.clone())),
            );
            doc.degree = degree.get(n.id.as_str()).copied().unwrap_or(0);
            doc.level = n.cycle.level;
            let slug = n.id.split_once(':').map_or(n.id.as_str(), |(_, s)| s);
            doc.exact = [stems(&n.title), stems(slug)]
                .into_iter()
                .chain(n.aliases.iter().map(|a| stems(a)))
                .collect();
            docs.push(doc);
        }
        for c in canvases {
            let content = std::iter::once(c.text.as_str())
                .chain(c.sections.iter().map(|s| s.text.as_str()))
                .collect::<Vec<_>>()
                .join(" ");
            let texts = vec![
                c.title.clone(),
                c.tags.join(" "),
                c.description.clone(),
                content.trim_matches(' ').to_string(),
            ];
            let mut doc = Doc::new(
                Kind::Canvas,
                c.id.clone(),
                texts,
                Item::Canvas(Box::new(c.clone())),
            );
            doc.exact = vec![stems(&c.title), stems(&c.id)];
            doc.sections = c
                .sections
                .iter()
                .map(|s| {
                    Doc::new(
                        Kind::Section,
                        s.id.clone(),
                        vec![s.title.clone(), s.text.clone()],
                        Item::Section,
                    )
                })
                .collect();
            docs.push(doc);
        }
        let mut vocab: BTreeSet<&str> = BTreeSet::new();
        let mut means = HashMap::new();
        for kind in [Kind::Node, Kind::Canvas, Kind::Section] {
            let targets: Vec<&Doc> = match kind {
                Kind::Section => docs.iter().flat_map(|d| d.sections.iter()).collect(),
                _ => docs.iter().filter(|d| d.kind == kind).collect(),
            };
            for field in 0..kind.fields().len() {
                let lengths: Vec<u32> = targets
                    .iter()
                    .map(|d| d.counts[field].total)
                    .filter(|t| *t > 0)
                    .collect();
                let mean = if lengths.is_empty() {
                    0.0
                } else {
                    lengths.iter().map(|l| *l as f64).sum::<f64>() / lengths.len() as f64
                };
                means.insert((kind, field), mean);
            }
            for d in &targets {
                for counts in &d.counts {
                    vocab.extend(counts.map.keys().map(String::as_str));
                }
            }
        }
        let vocab: Vec<String> = vocab.into_iter().map(str::to_string).collect();
        Self {
            docs,
            edges: Vec::new(),
            domains: Value::Null,
            vocab,
            means,
            synonyms: synonym_map(synonyms),
            associations: OnceLock::new(),
        }
    }

    /// Average length of a field (1 when the corpus has none, as the legacy `media or 1`).
    pub(crate) fn mean(&self, kind: Kind, field: usize) -> f64 {
        let m = self.means.get(&(kind, field)).copied().unwrap_or(0.0);
        if m == 0.0 { 1.0 } else { m }
    }
}
