//! Read-only relation-type suggestions from endpoint types, description verbs and graph usage.
//!
//! Port of the legacy `relacoes.py`. Suggestions never change a stored edge.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::{Edge, Graph, text};

const GENERIC: &str = "related-to";
const MIN_LISTED: f64 = 0.2;
const STRONG: f64 = 0.6;
const MAX_SUGGESTIONS: usize = 3;
const PASSIVES: &[&str] = &["por", "pelo", "pela", "pelos", "pelas", "by"];
const PARTICIPLES: &[&str] = &[
    "ado", "ada", "ados", "adas", "ido", "ida", "idos", "idas", "ed", "en", "ito", "ita", "to",
    "ta", "so", "sa",
];
const NON_VERBS: &[&str] = &[
    "cao", "coes", "mento", "mentos", "dade", "dades", "ade", "ades", "ivo", "ivos", "idor",
    "idores", "cia", "cias",
];

const TABLE: &[(&str, &str, &str, f64)] = &[
    ("service", "table", "persists-to", 1.0),
    ("module", "table", "persists-to", 0.8),
    ("flow", "table", "persists-to", 0.6),
    ("file", "table", "persists-to", 0.6),
    ("endpoint", "table", "persists-to", 0.7),
    ("service", "event", "publishes", 0.6),
    ("service", "event", "consumes", 0.6),
    ("module", "event", "publishes", 0.6),
    ("module", "event", "consumes", 0.6),
    ("flow", "event", "publishes", 0.5),
    ("flow", "event", "consumes", 0.5),
    ("endpoint", "event", "publishes", 0.6),
    ("service", "endpoint", "exposes", 1.0),
    ("service", "endpoint", "calls", 0.5),
    ("module", "endpoint", "exposes", 0.8),
    ("module", "endpoint", "calls", 0.4),
    ("flow", "endpoint", "calls", 0.6),
    ("service", "service", "depends-on", 0.6),
    ("service", "service", "calls", 0.5),
    ("module", "service", "part-of", 0.7),
    ("module", "service", "depends-on", 0.4),
    ("file", "service", "part-of", 0.8),
    ("file", "module", "part-of", 0.8),
    ("module", "module", "depends-on", 0.5),
    ("module", "module", "part-of", 0.4),
    ("service", "module", "depends-on", 0.4),
    ("service", "flow", "implements", 0.6),
    ("module", "flow", "implements", 0.6),
    ("service", "concept", "implements", 0.5),
    ("module", "concept", "implements", 0.5),
    ("file", "concept", "implements", 0.5),
    ("service", "business-rule", "applies-rule", 1.0),
    ("module", "business-rule", "applies-rule", 1.0),
    ("flow", "business-rule", "applies-rule", 1.0),
    ("endpoint", "business-rule", "applies-rule", 1.0),
    ("file", "business-rule", "applies-rule", 0.8),
    ("decision", "decision", "replaces", 0.6),
    ("*", "decision", "decided-by", 1.0),
    ("*", "runbook", "documented-in", 0.6),
    ("service", "research", "documented-in", 0.5),
    ("module", "research", "documented-in", 0.5),
    ("concept", "research", "documented-in", 0.5),
    ("business-rule", "research", "documented-in", 0.5),
    ("flow", "research", "documented-in", 0.5),
    ("endpoint", "research", "documented-in", 0.5),
    ("event", "research", "documented-in", 0.5),
    ("table", "research", "documented-in", 0.5),
];

const VERBS: &[(&str, &str, f64)] = &[
    ("persists-to", "grav", 1.0),
    ("persists-to", "persist", 1.0),
    ("persists-to", "salv", 1.0),
    ("persists-to", "armazen", 1.0),
    ("persists-to", "escrev", 0.9),
    ("persists-to", "insere", 0.9),
    ("persists-to", "insert", 0.9),
    ("persists-to", "write", 0.9),
    ("persists-to", "wrote", 0.9),
    ("persists-to", "writes", 0.9),
    ("persists-to", "store", 0.9),
    ("persists-to", "storing", 0.9),
    ("persists-to", "save", 1.0),
    ("persists-to", "atualiza", 0.6),
    ("persists-to", "update", 0.6),
    ("publishes", "public", 1.0),
    ("publishes", "emit", 1.0),
    ("publishes", "dispar", 0.9),
    ("publishes", "produz", 0.9),
    ("publishes", "produc", 0.9),
    ("publishes", "envia", 0.5),
    ("publishes", "publish", 1.0),
    ("publishes", "send", 0.5),
    ("publishes", "notifica", 0.5),
    ("consumes", "consom", 1.0),
    ("consumes", "consum", 1.0),
    ("consumes", "assin", 0.8),
    ("consumes", "escut", 0.8),
    ("consumes", "recebe", 0.7),
    ("consumes", "receb", 0.7),
    ("consumes", "subscrib", 0.8),
    ("consumes", "listen", 0.8),
    ("consumes", "reage", 0.6),
    ("consumes", "processa", 0.5),
    ("calls", "cham", 1.0),
    ("calls", "invoc", 1.0),
    ("calls", "invok", 1.0),
    ("calls", "call", 1.0),
    ("calls", "requisit", 0.8),
    ("calls", "request", 0.8),
    ("calls", "consulta", 0.7),
    ("calls", "acessa", 0.6),
    ("depends-on", "depend", 1.0),
    ("depends-on", "necessita", 0.8),
    ("depends-on", "precisa", 0.8),
    ("depends-on", "requer", 0.8),
    ("depends-on", "require", 0.8),
    ("depends-on", "need", 0.8),
    ("implements", "implement", 1.0),
    ("implements", "realiza", 0.7),
    ("implements", "executa", 0.6),
    ("implements", "materializa", 0.8),
    ("applies-rule", "aplic", 1.0),
    ("applies-rule", "valida", 0.9),
    ("applies-rule", "validate", 0.9),
    ("applies-rule", "exig", 0.9),
    ("applies-rule", "enforc", 1.0),
    ("applies-rule", "respeita", 0.9),
    ("applies-rule", "garante", 0.7),
    ("applies-rule", "verifica", 0.7),
    ("applies-rule", "checa", 0.7),
    ("applies-rule", "obedece", 0.9),
    ("applies-rule", "impoe", 0.8),
    ("documented-in", "document", 1.0),
    ("documented-in", "descrit", 0.8),
    ("documented-in", "descrev", 0.7),
    ("documented-in", "describ", 0.7),
    ("documented-in", "detalhado", 0.8),
    ("documented-in", "explicad", 0.8),
    ("part-of", "parte", 1.0),
    ("part-of", "compoe", 0.9),
    ("part-of", "pertence", 1.0),
    ("part-of", "integra", 0.8),
    ("part-of", "faz parte", 1.0),
    ("part-of", "part of", 1.0),
    ("part-of", "contido", 0.8),
    ("part-of", "contain", 0.6),
    ("exposes", "expoe", 1.0),
    ("exposes", "expos", 1.0),
    ("exposes", "expose", 1.0),
    ("exposes", "disponibiliza", 0.9),
    ("exposes", "oferece", 0.8),
    ("exposes", "serve", 0.6),
    ("decided-by", "decid", 1.0),
    ("decided-by", "adota", 0.9),
    ("decided-by", "adotou", 0.9),
    ("decided-by", "escolh", 0.8),
    ("decided-by", "definido", 0.6),
    ("decided-by", "adopt", 0.9),
    ("decided-by", "chose", 0.8),
    ("decided-by", "segue", 0.5),
    ("decided-by", "conforme", 0.5),
    ("replaces", "substitu", 1.0),
    ("replaces", "replac", 1.0),
    ("replaces", "suplanta", 1.0),
    ("replaces", "supersed", 1.0),
    ("replaces", "troca", 0.6),
    ("replaces", "migra", 0.5),
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    #[serde(rename = "type")]
    pub kind: String,
    pub confidence: f64,
    pub reason: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inverse: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Annotation {
    pub suggested_type: String,
    pub confidence_suggestion: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inverse_suggestion: bool,
}

#[derive(Default)]
struct Context {
    node_types: HashMap<String, String>,
    frequencies: HashMap<(String, String), HashMap<String, usize>>,
    existing: HashMap<(String, String), HashSet<String>>,
}

#[derive(Clone, Copy)]
struct Verb {
    weight: f64,
    passive: bool,
}

fn context(graph: &Graph) -> Context {
    let mut ctx = Context {
        node_types: graph
            .nodes
            .iter()
            .map(|node| (node.id.clone(), node.kind.clone()))
            .collect(),
        ..Default::default()
    };
    for edge in &graph.edges {
        ctx.existing
            .entry((edge.from.clone(), edge.to.clone()))
            .or_default()
            .insert(edge.kind.clone());
        if edge.kind == GENERIC || edge.cycle.status == crate::Status::Obsolete {
            continue;
        }
        let (Some(from), Some(to)) = (ctx.node_types.get(&edge.from), ctx.node_types.get(&edge.to))
        else {
            continue;
        };
        *ctx.frequencies
            .entry((from.clone(), to.clone()))
            .or_default()
            .entry(edge.kind.clone())
            .or_default() += 1;
    }
    ctx
}

fn table_signal(from: &str, to: &str) -> HashMap<String, f64> {
    let mut out = HashMap::new();
    for (source, target, kind, weight) in TABLE
        .iter()
        .filter(|(_, target, _, _)| *target == to)
        .filter(|(source, _, _, _)| *source == "*")
    {
        let _ = (source, target);
        out.insert((*kind).to_string(), *weight);
    }
    for (source, target, kind, weight) in TABLE
        .iter()
        .filter(|(source, target, _, _)| *source == from && *target == to)
    {
        let _ = (source, target);
        out.insert((*kind).to_string(), *weight);
    }
    out
}

fn terms(value: &str) -> Vec<String> {
    text::normalize(value)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|term| !term.is_empty())
        .map(str::to_string)
        .collect()
}

fn matches_root(term: &str, root: &str) -> bool {
    if term == root || text::radical(term) == root {
        return true;
    }
    if NON_VERBS.iter().any(|suffix| term.ends_with(suffix)) || !term.starts_with(root) {
        return false;
    }
    root.len() >= 5 || term.len() <= root.len() + 4
}

fn verb_signals(description: &str) -> HashMap<String, Verb> {
    let tokens = terms(description);
    let joined = tokens.join(" ");
    let mut out: HashMap<String, Verb> = HashMap::new();
    for (kind, root, weight) in VERBS {
        for (i, token) in tokens.iter().enumerate() {
            if !matches_root(token, root) {
                continue;
            }
            let next = tokens.get(i + 1).map(String::as_str).unwrap_or("");
            let passive = PASSIVES.contains(&next)
                && PARTICIPLES.iter().any(|suffix| token.ends_with(suffix));
            let entry = out.entry((*kind).to_string()).or_insert(Verb {
                weight: *weight,
                passive,
            });
            if *weight > entry.weight || (*weight == entry.weight && passive && !entry.passive) {
                *entry = Verb {
                    weight: *weight,
                    passive,
                };
            }
        }
    }
    for (kind, root, weight) in VERBS.iter().filter(|(_, root, _)| root.contains(' ')) {
        if *weight > 0.0 && joined.contains(root) {
            out.entry((*kind).to_string()).or_insert(Verb {
                weight: *weight,
                passive: false,
            });
        }
    }
    out
}

fn candidates(
    from: &str,
    to: &str,
    verbs: &HashMap<String, Verb>,
    counts: &HashMap<String, usize>,
    direct: bool,
) -> HashMap<String, (f64, String)> {
    let table = table_signal(from, to);
    let total: usize = counts.values().sum();
    let mut kinds: HashSet<String> = table.keys().cloned().collect();
    kinds.extend(
        verbs
            .iter()
            .filter(|(_, v)| v.passive != direct)
            .map(|(k, _)| k.clone()),
    );
    kinds.extend(counts.keys().cloned());
    let mut out = HashMap::new();
    for kind in kinds {
        let verb = verbs.get(&kind).filter(|v| v.passive != direct);
        let verb_weight = verb.map(|v| v.weight).unwrap_or(0.0);
        let frequency = counts.get(&kind).copied().unwrap_or(0) as f64 / total.max(1) as f64;
        let table_weight = table.get(&kind).copied().unwrap_or(0.0);
        let mut confidence = 0.5 * table_weight + 0.35 * verb_weight + 0.15 * frequency;
        if verb_weight == 0.0 {
            confidence = confidence.min(0.59);
        }
        if confidence <= 0.0 {
            continue;
        }
        let mut reasons = Vec::new();
        if table_weight > 0.0 {
            reasons.push(format!("node types {} → {}", from, to));
        }
        if verb_weight > 0.0 {
            reasons.push(if !direct {
                "description verb (inverse direction)".to_string()
            } else {
                "description verb".to_string()
            });
        }
        if frequency > 0.0 {
            reasons.push(format!(
                "{}% of graph relations between these node types",
                (frequency * 100.0).round_ties_even() as u32
            ));
        }
        out.insert(kind, (confidence, reasons.join("; ")));
    }
    out
}

/// Returns up to three relation candidates, ranked by confidence then type.
/// `ignore` is excluded from graph frequency when re-evaluating an existing edge.
pub fn suggest(
    graph: &Graph,
    from: &str,
    to: &str,
    description: &str,
    valid_types: &[String],
    ignore: Option<&Edge>,
    exclude: &[String],
) -> Vec<Suggestion> {
    let ctx = context(graph);
    suggest_with_context(&ctx, from, to, description, valid_types, ignore, exclude)
}

fn suggest_with_context(
    ctx: &Context,
    from: &str,
    to: &str,
    description: &str,
    valid_types: &[String],
    ignore: Option<&Edge>,
    exclude: &[String],
) -> Vec<Suggestion> {
    let (Some(from_kind), Some(to_kind)) = (
        ctx.node_types.get(from).cloned(),
        ctx.node_types.get(to).cloned(),
    ) else {
        return Vec::new();
    };
    let direct_pair = (from_kind.clone(), to_kind.clone());
    let reverse_pair = (to_kind.clone(), from_kind.clone());
    if let Some(edge) = ignore
        && edge.kind != GENERIC
        && edge.cycle.status != crate::Status::Obsolete
        && direct_pair
            == (
                ctx.node_types.get(&edge.from).cloned().unwrap_or_default(),
                ctx.node_types.get(&edge.to).cloned().unwrap_or_default(),
            )
    {
        let mut counts = ctx
            .frequencies
            .get(&direct_pair)
            .cloned()
            .unwrap_or_default();
        if let Some(count) = counts.get_mut(&edge.kind) {
            *count = count.saturating_sub(1);
        }
        let direct_counts = counts;
        let reverse_counts = ctx
            .frequencies
            .get(&reverse_pair)
            .cloned()
            .unwrap_or_default();
        return rank_candidates(
            ctx,
            from,
            to,
            &from_kind,
            &to_kind,
            description,
            valid_types,
            exclude,
            direct_counts,
            reverse_counts,
        );
    }
    let direct_counts = ctx
        .frequencies
        .get(&direct_pair)
        .cloned()
        .unwrap_or_default();
    let reverse_counts = ctx
        .frequencies
        .get(&reverse_pair)
        .cloned()
        .unwrap_or_default();
    rank_candidates(
        ctx,
        from,
        to,
        &from_kind,
        &to_kind,
        description,
        valid_types,
        exclude,
        direct_counts,
        reverse_counts,
    )
}

#[allow(clippy::too_many_arguments)]
fn rank_candidates(
    ctx: &Context,
    from: &str,
    to: &str,
    from_kind: &str,
    to_kind: &str,
    description: &str,
    valid_types: &[String],
    exclude: &[String],
    direct_counts: HashMap<String, usize>,
    reverse_counts: HashMap<String, usize>,
) -> Vec<Suggestion> {
    let verbs = verb_signals(description);
    let direct_table = table_signal(from_kind, to_kind);
    let reverse_table = table_signal(to_kind, from_kind);
    let mut directed_verbs = HashMap::new();
    for (kind, verb) in verbs {
        let inverse = (reverse_table.contains_key(&kind) && !direct_table.contains_key(&kind))
            || (verb.passive
                && !(direct_table.contains_key(&kind) && !reverse_table.contains_key(&kind)));
        directed_verbs.insert(
            kind,
            Verb {
                weight: verb.weight,
                passive: inverse,
            },
        );
    }

    let mut found: HashMap<String, Suggestion> = HashMap::new();
    for (direct, left, right, counts) in [
        (true, from_kind, to_kind, &direct_counts),
        (false, to_kind, from_kind, &reverse_counts),
    ] {
        for (kind, (confidence, reason)) in candidates(left, right, &directed_verbs, counts, direct)
        {
            if !direct && !directed_verbs.get(&kind).is_some_and(|verb| verb.passive) {
                continue;
            }
            let rounded = (confidence.min(1.0) * 100.0).round_ties_even() / 100.0;
            if kind == GENERIC
                || exclude.contains(&kind)
                || rounded < MIN_LISTED
                || !valid_types.contains(&kind)
            {
                continue;
            }
            let collision = if direct {
                ctx.existing.get(&(from.to_string(), to.to_string()))
            } else {
                ctx.existing.get(&(to.to_string(), from.to_string()))
            };
            if collision.is_some_and(|types| types.contains(&kind)) {
                continue;
            }
            let candidate = Suggestion {
                kind: kind.clone(),
                confidence: rounded,
                reason,
                inverse: !direct,
            };
            if found
                .get(&kind)
                .is_none_or(|current| candidate.confidence > current.confidence)
            {
                found.insert(kind, candidate);
            }
        }
    }
    let mut out: Vec<_> = found.into_values().collect();
    out.sort_by(|a, b| {
        b.confidence
            .total_cmp(&a.confidence)
            .then(a.kind.cmp(&b.kind))
    });
    out.truncate(MAX_SUGGESTIONS);
    out
}

/// Annotation shown only for active generic edges with a strong suggestion.
pub fn annotate(graph: &Graph, edge: &Edge, valid_types: &[String]) -> Option<Annotation> {
    annotate_with_context(&context(graph), edge, valid_types)
}

/// Annotates several edges while building graph frequencies only once.
pub fn annotate_many<'a>(
    graph: &Graph,
    edges: impl IntoIterator<Item = &'a Edge>,
    valid_types: &[String],
) -> Vec<Option<Annotation>> {
    let ctx = context(graph);
    edges
        .into_iter()
        .map(|edge| annotate_with_context(&ctx, edge, valid_types))
        .collect()
}

fn annotate_with_context(ctx: &Context, edge: &Edge, valid_types: &[String]) -> Option<Annotation> {
    if edge.kind != GENERIC || edge.cycle.status == crate::Status::Obsolete {
        return None;
    }
    let suggestions = suggest_with_context(
        ctx,
        &edge.from,
        &edge.to,
        &edge.description,
        valid_types,
        Some(edge),
        &[],
    );
    let best = suggestions.first().filter(|s| s.confidence >= STRONG)?;
    Some(Annotation {
        suggested_type: best.kind.clone(),
        confidence_suggestion: best.confidence,
        inverse_suggestion: best.inverse,
    })
}

/// Warning attached to a newly written generic edge when its description strongly suggests a type.
pub fn warning(edge: &Edge, suggestion: Option<&Suggestion>) -> Option<String> {
    if edge.kind != GENERIC {
        return None;
    }
    let best = suggestion.filter(|s| s.confidence >= STRONG)?;
    if best.inverse {
        Some(format!(
            "'{GENERIC}' is generic: the description suggests '{}' in the inverse direction ({} → {}), confidence {}; consider linking in the opposite direction ({})",
            best.kind, edge.to, edge.from, best.confidence, best.reason
        ))
    } else {
        Some(format!(
            "'{GENERIC}' is generic: consider '{}' (confidence {}; {}). If the description confirms it, retype this edge",
            best.kind, best.confidence, best.reason
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cycle, Node, Schema, lifecycle, time};
    use std::collections::BTreeMap;

    fn cycle() -> Cycle {
        lifecycle::new_cycle(&Schema::default(), time::now())
    }

    fn node(id: &str, kind: &str) -> Node {
        Node {
            id: id.into(),
            kind: kind.into(),
            title: id.into(),
            summary: id.into(),
            details: None,
            tags: vec![],
            sources: vec![],
            domain: None,
            domain_origin: None,
            aliases: vec![],
            alias_origin: BTreeMap::new(),
            rejected_aliases: vec![],
            distinct_from: vec![],
            cycle: cycle(),
            provenance: Default::default(),
            extra: BTreeMap::new(),
        }
    }

    fn graph(from_kind: &str, to_kind: &str) -> Graph {
        Graph {
            nodes: vec![node("a:one", from_kind), node("b:two", to_kind)],
            ..Default::default()
        }
    }

    fn types() -> Vec<String> {
        crate::schema::Schema::default().relation_types
    }

    #[test]
    fn suggests_specific_relations_and_never_suggests_generic() {
        let graph = graph("service", "table");
        let out = suggest(
            &graph,
            "a:one",
            "b:two",
            "the service writes each balance",
            &types(),
            None,
            &[],
        );
        assert_eq!(out[0].kind, "persists-to");
        assert!(out[0].confidence >= STRONG);
        assert!(!out.iter().any(|item| item.kind == GENERIC));
    }

    #[test]
    fn passive_and_active_voice_choose_the_relation_direction() {
        let g = graph("event", "service");
        let out = suggest(
            &g,
            "a:one",
            "b:two",
            "the event is published by this service",
            &types(),
            None,
            &[],
        );
        assert_eq!((out[0].kind.as_str(), out[0].inverse), ("publishes", true));

        let g = graph("service", "event");
        let out = suggest(
            &g,
            "a:one",
            "b:two",
            "the service publishes this event",
            &types(),
            None,
            &[],
        );
        assert_eq!((out[0].kind.as_str(), out[0].inverse), ("publishes", false));
    }

    #[test]
    fn suggestions_respect_existing_edges_schema_and_annotation_threshold() {
        let mut graph = graph("service", "table");
        let types = types();
        let edge = Edge {
            id: "a:one|related-to|b:two".into(),
            from: "a:one".into(),
            kind: GENERIC.into(),
            to: "b:two".into(),
            description: "the service writes the balance".into(),
            proximity: 0.5,
            sources: vec![],
            extracted: false,
            cycle: cycle(),
            provenance: Default::default(),
            extra: BTreeMap::new(),
        };
        graph.edges.push(edge.clone());
        assert_eq!(
            annotate(&graph, &edge, &types).unwrap().suggested_type,
            "persists-to"
        );

        let mut excluded = types.clone();
        excluded.retain(|kind| kind != "persists-to");
        assert!(
            suggest(
                &graph,
                "a:one",
                "b:two",
                &edge.description,
                &excluded,
                Some(&edge),
                &[]
            )
            .is_empty()
        );

        let no_verb = suggest(
            &graph,
            "a:one",
            "b:two",
            "table for the balance",
            &types,
            None,
            &[],
        );
        assert!(no_verb.iter().all(|item| item.confidence < STRONG));
    }

    #[test]
    fn an_existing_specific_edge_is_not_suggested_again() {
        let mut graph = graph("service", "table");
        graph.edges.push(Edge {
            id: "a:one|persists-to|b:two".into(),
            from: "a:one".into(),
            kind: "persists-to".into(),
            to: "b:two".into(),
            description: "writes".into(),
            proximity: 0.5,
            sources: vec![],
            extracted: false,
            cycle: cycle(),
            provenance: Default::default(),
            extra: BTreeMap::new(),
        });
        assert!(suggest(&graph, "a:one", "b:two", "writes", &types(), None, &[]).is_empty());
    }

    #[test]
    fn edge_suggestions_match_python_for_direct_and_inverse_edges() {
        use std::process::Command;

        let fixture = serde_json::json!({
            "nodes": [
                {"id": "servico:gravador", "tipo": "servico"},
                {"id": "tabela:registros", "tipo": "tabela"}
            ],
            "edges": [
                {
                    "origem": "servico:gravador", "tipo": "relacionado-a", "destino": "tabela:registros",
                    "descricao": "service persists to table", "status": "ativo"
                },
                {
                    "origem": "tabela:registros", "tipo": "relacionado-a", "destino": "servico:gravador",
                    "descricao": "table is persisted by service", "status": "ativo"
                }
            ],
            "schema": {"tiposRelacao": ["persiste-em", "relacionado-a"]}
        });
        let script = r#"
import copy, json, sys
from kglib import modelo, relacoes
f = json.loads(sys.argv[1])
graph = {
    "nos": f["nodes"],
    "arestas": [{
        **edge,
        "id": modelo.id_aresta(edge["origem"], edge["tipo"], edge["destino"]),
        "ciclo": {"status": edge["status"]}
    } for edge in f["edges"]]
}
before = copy.deepcopy(graph)
def type_en(value):
    return (value.replace("persiste-em", "persists-to").replace("relacionado-a", "related-to")
        .replace("servico", "service").replace("tabela", "table"))
def reason_en(value):
    return (type_en(value)
        .replace("par de tipos ", "node types ")
        .replace("verbo da descrição", "description verb")
        .replace("(sentido inverso)", "(inverse direction)"))
def warning_en(value):
    if value is None:
        return None
    value = (type_en(value)
        .replace("é genérico: considere", "is generic: consider")
        .replace("é genérico: a descrição sugere", "is generic: the description suggests")
        .replace("no sentido inverso", "in the inverse direction")
        .replace("confiança", "confidence")
        .replace("par de tipos ", "node types ")
        .replace("verbo da descrição", "description verb")
        .replace("(sentido inverso)", "(inverse direction)")
        .replace("considere ligar na direção oposta", "consider linking in the opposite direction"))
    # Python appends an executable CLI command; Rust keeps the warning concise.
    if ". Se a descrição confirma," in value:
        value = value.split(". Se a descrição confirma,", 1)[0] + \
            ". If the description confirms it, retype this edge"
    return value
out = []
for edge in graph["arestas"]:
    suggestions, warning = modelo.sugestoes_aresta(graph, edge, f["schema"])
    annotation = relacoes.anotar(graph, edge, f["schema"]["tiposRelacao"])
    out.append({
        "suggestions": [{
            "type": type_en(item["tipo"]), "confidence": item["confianca"],
            "reason": reason_en(item["motivo"]),
            **({"inverse": True} if item.get("inverter") else {})
        } for item in suggestions],
        "annotation": ({
            "type": type_en(annotation["tipoSugerido"]),
            "confidence": annotation["confiancaSugestao"],
            **({"inverse": True} if annotation.get("inverterSugestao") else {})
        } if annotation else None),
        "warning": warning_en(warning)
    })
print(json.dumps({"cases": out, "unchanged": graph == before}))
"#;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(std::path::Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(fixture.to_string())
            .env("PYTHONPATH", root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Python reference failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

        let schema = Schema {
            relation_types: vec!["persists-to".into(), GENERIC.into()],
            ..Default::default()
        };
        let graph = Graph {
            nodes: vec![
                node("service:gravador", "service"),
                node("table:registros", "table"),
            ],
            edges: fixture["edges"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    let from = item["origem"]
                        .as_str()
                        .unwrap()
                        .replace("servico:", "service:")
                        .replace("tabela:", "table:");
                    let to = item["destino"]
                        .as_str()
                        .unwrap()
                        .replace("servico:", "service:")
                        .replace("tabela:", "table:");
                    Edge {
                        id: crate::edge_id(&from, GENERIC, &to),
                        from,
                        kind: GENERIC.into(),
                        to,
                        description: item["descricao"].as_str().unwrap().into(),
                        proximity: 0.65,
                        sources: Vec::new(),
                        extracted: false,
                        cycle: cycle(),
                        provenance: Default::default(),
                        extra: BTreeMap::new(),
                    }
                })
                .collect(),
            ..Default::default()
        };
        let before = serde_json::to_value(&graph).unwrap();
        let cases: Vec<_> = graph
            .edges
            .iter()
            .map(|edge| {
                let suggestions = suggest(
                    &graph,
                    &edge.from,
                    &edge.to,
                    &edge.description,
                    &schema.relation_types,
                    Some(edge),
                    std::slice::from_ref(&edge.kind),
                );
                let annotation = annotate(&graph, edge, &schema.relation_types);
                serde_json::json!({
                    "suggestions": suggestions,
                    "annotation": annotation.map(|a| serde_json::json!({
                        "type": a.suggested_type,
                        "confidence": a.confidence_suggestion,
                        "inverse": a.inverse_suggestion
                    })).map(|mut a| {
                        if a["inverse"] == false {
                            a.as_object_mut().unwrap().remove("inverse");
                        }
                        a
                    }),
                    "warning": warning(edge, suggestions.first())
                })
            })
            .collect();
        let actual = serde_json::json!({
            "cases": cases,
            "unchanged": serde_json::to_value(&graph).unwrap() == before
        });
        assert_eq!(actual, expected);
    }
}
