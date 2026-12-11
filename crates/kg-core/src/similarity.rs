//! Near-duplicate scoring, ported from `kglib/similaridade.py`.
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::Serialize;

use crate::{Graph, Node, Status, text};

pub const REJECT_THRESHOLD: f64 = 0.85;
pub const WARNING_THRESHOLD: f64 = 0.6;
pub const READ_THRESHOLD: f64 = 0.75;
const NAME_WEIGHT: u32 = 3;
const SUMMARY_WEIGHT: u32 = 1;
const SLUG_BONUS: f64 = 0.1;
const SLUG_DISTANCE: usize = 3;

const STOP_WORDS: &str = "a o e as os um uma uns umas de do da dos das em no na nos nas num numa por pelo pela pelos pelas para pra com sem sob sobre entre ate ao aos que se ou mas nao sim ja como mais menos muito cada todo toda todos todas ser estar ter eh e foi sao esta este esse essa isso isto ele ela eles elas seu sua seus suas lhe quando onde qual quais the of and or to in on at by for with from as is are be this that it its an not no via vs";

static TERM: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"[a-z0-9]+").unwrap());
static STOP: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| STOP_WORDS.split_whitespace().collect());

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: String,
    pub title: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub similarity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairNode {
    pub id: String,
    pub title: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairCandidate {
    pub a: PairNode,
    pub b: PairNode,
    pub similarity: f64,
}

fn radical(term: &str) -> String {
    if term.len() < 4 {
        return term.to_string();
    }
    for (suffix, replacement, minimum) in [
        ("coes", "cao", 5),
        ("oes", "ao", 5),
        ("aes", "ao", 5),
        ("ais", "al", 5),
        ("eis", "el", 5),
        ("ies", "y", 5),
        ("gens", "gem", 5),
        ("ores", "or", 5),
        ("ares", "ar", 5),
        ("sses", "ss", 5),
    ] {
        if let Some(prefix) = term.strip_suffix(suffix) {
            if term.len() >= minimum {
                return format!("{prefix}{replacement}");
            }
            return term.to_string();
        }
    }
    if term.ends_with('s')
        && !term.ends_with("ss")
        && !term.ends_with("us")
        && !term.ends_with("is")
    {
        return term[..term.len() - 1].to_string();
    }
    term.to_string()
}

pub(crate) fn useful_terms(value: &str) -> HashSet<String> {
    radicals(value)
        .into_iter()
        .filter(|t| {
            !STOP.contains(t.as_str()) && (t.len() > 1 || t.chars().all(|c| c.is_ascii_digit()))
        })
        .collect()
}

pub(crate) fn radicals(value: &str) -> HashSet<String> {
    TERM.find_iter(&text::normalize(value))
        .map(|m| radical(m.as_str()))
        .collect()
}

fn vector(node: &Node) -> HashMap<String, u32> {
    let mut names = useful_terms(&node.title);
    for alias in &node.aliases {
        names.extend(useful_terms(alias));
    }
    let mut v: HashMap<String, u32> = names.into_iter().map(|t| (t, NAME_WEIGHT)).collect();
    for term in useful_terms(&node.summary) {
        *v.entry(term).or_default() += SUMMARY_WEIGHT;
    }
    v
}

fn norm(v: &HashMap<String, u32>) -> f64 {
    (v.values().map(|x| f64::from(*x * *x)).sum::<f64>()).sqrt()
}

pub(crate) fn osa_distance(a: &str, b: &str, limit: usize) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > limit {
        return limit + 1;
    }
    let mut prev2: Option<Vec<usize>> = None;
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut row = vec![0; b.len() + 1];
        row[0] = i + 1;
        let mut minimum = row[0];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            row[j + 1] = (prev[j + 1] + 1).min(row[j] + 1).min(prev[j] + cost);
            if i > 0 && j > 0 && ca == &b[j - 1] && a[i - 1] == *cb {
                row[j + 1] = row[j + 1].min(prev2.as_ref().unwrap()[j - 1] + 1);
            }
            minimum = minimum.min(row[j + 1]);
        }
        if minimum > limit {
            return limit + 1;
        }
        prev2 = Some(prev);
        prev = row;
    }
    if prev[b.len()] <= limit {
        prev[b.len()]
    } else {
        limit + 1
    }
}

fn slugs_close(a: &str, b: &str) -> bool {
    fn slug(s: &str) -> &str {
        match s.split_once(':') {
            Some((_, tail)) => tail,
            None => s,
        }
    }
    osa_distance(slug(a), slug(b), SLUG_DISTANCE) <= SLUG_DISTANCE
}

pub fn compatible_types(a: &str, b: &str) -> bool {
    a == b
        || (["concept", "research", "decision"].contains(&a)
            && ["concept", "research", "decision"].contains(&b))
}

pub fn score(a: &Node, b: &Node) -> f64 {
    if !compatible_types(&a.kind, &b.kind) {
        return 0.0;
    }
    let av = vector(a);
    let bv = vector(b);
    if av.is_empty() || bv.is_empty() {
        return 0.0;
    }
    let (small, large) = if av.len() <= bv.len() {
        (&av, &bv)
    } else {
        (&bv, &av)
    };
    let dot: f64 = small
        .iter()
        .map(|(term, weight)| f64::from(*weight * large.get(term).copied().unwrap_or_default()))
        .sum();
    if dot == 0.0 {
        return 0.0;
    }
    let mut similarity = dot / (norm(&av) * norm(&bv));
    if slugs_close(&a.id, &b.id) {
        similarity += SLUG_BONUS;
    }
    ((similarity.min(1.0) * 1000.0 + 0.5).floor()) / 1000.0
}

fn declared_distinct(a: &Node, b: &Node) -> bool {
    a.distinct_from.contains(&b.id) || b.distinct_from.contains(&a.id)
}

/// Candidates are non-obsolete, compatible nodes above the given threshold, strongest first.
pub fn candidates(
    graph: &Graph,
    node: &Node,
    threshold: f64,
    ignored: &[String],
) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = graph
        .nodes
        .iter()
        .filter(|other| {
            other.id != node.id
                && !ignored.contains(&other.id)
                && other.cycle.status != Status::Obsolete
                && compatible_types(&node.kind, &other.kind)
                && !declared_distinct(node, other)
        })
        .filter_map(|other| {
            let similarity = score(node, other);
            (similarity >= threshold).then(|| Candidate {
                id: other.id.clone(),
                title: other.title.clone(),
                kind: other.kind.clone(),
                similarity,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.similarity
            .total_cmp(&a.similarity)
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// All non-obsolete, compatible, non-distinct node pairs above a threshold, strongest first.
pub fn pairs(graph: &Graph, threshold: f64) -> Vec<PairCandidate> {
    let nodes: Vec<_> = graph
        .nodes
        .iter()
        .filter(|node| node.cycle.status != Status::Obsolete)
        .collect();
    let mut out = Vec::new();
    for (i, a) in nodes.iter().enumerate() {
        for b in &nodes[i + 1..] {
            if !compatible_types(&a.kind, &b.kind) || declared_distinct(a, b) {
                continue;
            }
            let similarity = score(a, b);
            if similarity < threshold {
                continue;
            }
            let (first, second) = if a.id <= b.id { (*a, *b) } else { (*b, *a) };
            let pair_node = |node: &Node| PairNode {
                id: node.id.clone(),
                title: node.title.clone(),
                kind: node.kind.clone(),
            };
            out.push(PairCandidate {
                a: pair_node(first),
                b: pair_node(second),
                similarity,
            });
        }
    }
    out.sort_by(|a, b| {
        b.similarity
            .total_cmp(&a.similarity)
            .then_with(|| a.a.id.cmp(&b.a.id))
            .then_with(|| a.b.id.cmp(&b.b.id))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cycle, Provenance, time};

    fn node(id: &str, title: &str, summary: &str) -> Node {
        Node {
            id: id.into(),
            kind: "concept".into(),
            title: title.into(),
            summary: summary.into(),
            details: None,
            tags: vec![],
            sources: vec![],
            domain: None,
            domain_origin: None,
            aliases: vec![],
            alias_origin: Default::default(),
            rejected_aliases: vec![],
            distinct_from: vec![],
            cycle: Cycle {
                created_at: time::now(),
                validated_at: time::now(),
                next_review_at: time::now(),
                level: 0,
                stable_streak: 0,
                reviews: 0,
                status: Status::Active,
                history: vec![],
                divergences: vec![],
                suspect_by: vec![],
                status_before_suspect: None,
            },
            provenance: Provenance::default(),
            extra: Default::default(),
        }
    }

    #[test]
    fn scores_pt_en_tokens_and_honors_type_distinction_and_status() {
        let a = node(
            "concept:payment-limits",
            "Payment limits",
            "withdrawal account limits",
        );
        let b = node(
            "decision:payment-limit",
            "Payment limit",
            "withdrawal account limits",
        );
        assert!(score(&a, &b) >= 0.6);
        let mut incompatible = b.clone();
        incompatible.kind = "service".into();
        assert_eq!(score(&a, &incompatible), 0.0);
        let mut graph = Graph {
            nodes: vec![b.clone()],
            ..Default::default()
        };
        assert_eq!(candidates(&graph, &a, WARNING_THRESHOLD, &[]).len(), 1);
        graph.nodes[0].distinct_from.push(a.id.clone());
        assert!(candidates(&graph, &a, WARNING_THRESHOLD, &[]).is_empty());
        graph.nodes[0].distinct_from.clear();
        graph.nodes[0].cycle.status = Status::Obsolete;
        assert!(candidates(&graph, &a, WARNING_THRESHOLD, &[]).is_empty());
    }

    #[test]
    fn restricted_damerau_distance_handles_transposition_and_cutoff() {
        assert_eq!(osa_distance("ca", "ac", 1), 1);
        assert_eq!(osa_distance("abcdef", "uvwxyz", 2), 3);
        assert!(radicals("gas").contains("gas"));
    }

    #[test]
    fn all_pairs_are_stable_and_exclude_obsolete_or_declared_distinct_nodes() {
        let mut a = node(
            "concept:payment-limits",
            "Payment limits",
            "withdrawal limits for each account",
        );
        let mut b = node(
            "decision:payment-limit",
            "Payment limit",
            "withdrawal limits for each account",
        );
        let mut c = node(
            "concept:retired-limits",
            "Payment limits",
            "withdrawal limits for each account",
        );
        let d = node(
            "concept:separate-limits",
            "Payment limits",
            "withdrawal limits for each account",
        );
        a.distinct_from.push(d.id.clone());
        c.distinct_from.push(a.id.clone());
        b.cycle.status = Status::Obsolete;
        let graph = Graph {
            nodes: vec![d, c, b, a],
            ..Default::default()
        };

        let pairs = pairs(&graph, READ_THRESHOLD);
        assert_eq!(pairs.len(), 1);
        assert_eq!(
            (pairs[0].a.id.as_str(), pairs[0].b.id.as_str()),
            ("concept:retired-limits", "concept:separate-limits")
        );
    }
}
