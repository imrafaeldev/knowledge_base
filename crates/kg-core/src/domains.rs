//! Deterministic domain inference from source repositories, graph neighbors, task tags and text.
use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use crate::{Graph, KgError, Node, Status, ops::Ctx, schema::Schema, similarity};

const WEIGHTS: [(&str, f64); 4] = [
    ("repo", 0.45),
    ("neighbors", 0.3),
    ("task", 0.3),
    ("text", 0.1),
];
const CONFIDENCE_THRESHOLD: f64 = 0.6;
const MARGIN_THRESHOLD: f64 = 0.2;
const SUGGESTION_THRESHOLD: f64 = 0.25;
const INFERRED_WEIGHT: f64 = 0.5;
const TASK_WIN_THRESHOLD: f64 = 0.7;
const STOPS: &str = "para como pela pelo pelas pelos esta este esse essa sobre entre mais muito quando cada todo toda todos todas sera sao ser uma uns";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainCandidate {
    pub domain: String,
    pub confidence: f64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inference {
    pub domain: Option<String>,
    pub confidence: f64,
    pub reason: Option<String>,
    pub candidates: Vec<DomainCandidate>,
    pub signals: Vec<String>,
    pub conflict: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Classified {
    pub id: String,
    pub domain: String,
    pub confidence: f64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unclassified {
    pub id: String,
    pub candidates: Vec<DomainCandidate>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchInference {
    pub classified: Vec<Classified>,
    pub unclassified: Vec<Unclassified>,
}

#[derive(Clone)]
struct Signal {
    name: &'static str,
    distribution: HashMap<String, f64>,
    force: f64,
    reasons: HashMap<String, String>,
}

fn empty() -> Inference {
    Inference {
        domain: None,
        confidence: 0.0,
        reason: None,
        candidates: vec![],
        signals: vec![],
        conflict: false,
    }
}

pub fn eligible(node: &Node) -> bool {
    node.domain.is_none()
        && node.domain_origin != Some(crate::model::DomainOrigin::None)
        && !node
            .tags
            .iter()
            .any(|t| t == "extraido" || t == "extracted")
        && node.cycle.status != Status::Obsolete
}

pub fn repo_map(schema: &Schema) -> HashMap<String, String> {
    schema
        .domains
        .iter()
        .flat_map(|domain| {
            domain
                .extra
                .get("repos")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|repo| repo.as_str())
                .map(|repo| (repo.to_string(), domain.id.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn repos_without_domain(schema: &Schema) -> HashSet<String> {
    schema
        .extra
        .get("reposWithoutDomain")
        .or_else(|| schema.extra.get("reposSemDominio"))
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_string)
        .collect()
}

/// Repository-map validation shared by schema validation and the graph validator.
pub fn repository_errors(schema: &Schema) -> Vec<KgError> {
    let mut errors = Vec::new();
    let mut owners: HashMap<&str, (&str, usize)> = HashMap::new();
    for (i, domain) in schema.domains.iter().enumerate() {
        let Some(value) = domain.extra.get("repos") else {
            continue;
        };
        let path = format!("domains[{i}].repos");
        let Some(repos) = value.as_array().filter(|repos| {
            repos
                .iter()
                .all(|repo| repo.as_str().is_some_and(|repo| !repo.trim().is_empty()))
        }) else {
            errors.push(
                KgError::invalid(format!("{} must be a list of repository names", path)).at(path),
            );
            continue;
        };
        for (j, repo) in repos
            .iter()
            .filter_map(serde_json::Value::as_str)
            .enumerate()
        {
            if let Some((owner, _)) = owners.get(repo) {
                errors.push(
                    KgError::invalid(format!(
                        "repository {repo:?} is mapped more than once (domains {owner:?} and {:?})",
                        domain.id
                    ))
                    .at(format!("domains[{i}].repos[{j}]")),
                );
            } else {
                owners.insert(repo, (&domain.id, i));
            }
        }
    }
    if let Some(value) = schema
        .extra
        .get("reposWithoutDomain")
        .or_else(|| schema.extra.get("reposSemDominio"))
    {
        let Some(repos) = value.as_array().filter(|repos| {
            repos
                .iter()
                .all(|repo| repo.as_str().is_some_and(|repo| !repo.trim().is_empty()))
        }) else {
            errors.push(
                KgError::invalid("reposSemDominio must be a list of repository names")
                    .at("reposSemDominio"),
            );
            return errors;
        };
        let mut seen = HashSet::new();
        for (i, repo) in repos
            .iter()
            .filter_map(serde_json::Value::as_str)
            .enumerate()
        {
            if !seen.insert(repo) {
                errors.push(
                    KgError::invalid(format!(
                        "repository {repo:?} is repeated in reposSemDominio"
                    ))
                    .at(format!("reposSemDominio[{i}]")),
                );
            }
            if let Some((owner, _)) = owners.get(repo) {
                errors.push(KgError::invalid(format!("repository {repo:?} is both mapped to domain {owner:?} and marked without a domain"))
                    .at(format!("reposSemDominio[{i}]")));
            }
        }
    }
    errors
}

/// Repositories used by nodes but neither mapped to a domain nor explicitly exempted.
pub fn unmapped_repositories(graph: &Graph, schema: &Schema) -> BTreeMap<String, usize> {
    let map = repo_map(schema);
    if map.is_empty() {
        return BTreeMap::new();
    }
    let exempt = repos_without_domain(schema);
    let mut cited = BTreeMap::new();
    for node in &graph.nodes {
        let repos = crate::sources::repos(&node.sources);
        for repo in repos {
            if repo != "workspace" && !map.contains_key(&repo) && !exempt.contains(&repo) {
                *cited.entry(repo).or_default() += 1;
            }
        }
    }
    cited
}

fn signal_repo(node: &Node, map: &HashMap<String, String>) -> Option<Signal> {
    let mut repos: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for repo in crate::sources::repos(&node.sources) {
        if let Some(domain) = map.get(&repo) {
            repos.entry(domain.clone()).or_default().push(repo);
        }
    }
    let total: usize = repos.values().map(Vec::len).sum();
    if total == 0 {
        return None;
    }
    let mut distribution = HashMap::new();
    let mut reasons = HashMap::new();
    for (domain, items) in repos {
        let mut items = items;
        items.sort();
        distribution.insert(domain.clone(), items.len() as f64 / total as f64);
        reasons.insert(
            domain,
            format!(
                "{} {}",
                if items.len() == 1 {
                    "repository"
                } else {
                    "repositories"
                },
                items.join(", ")
            ),
        );
    }
    Some(Signal {
        name: "repo",
        distribution,
        force: 1.0,
        reasons,
    })
}

fn node_weight(node: &Node) -> f64 {
    if node.domain_origin == Some(crate::model::DomainOrigin::Inferred) {
        INFERRED_WEIGHT
    } else {
        1.0
    }
}

fn add_vote(votes: &mut HashMap<String, f64>, domain: &str, weight: f64) {
    *votes.entry(domain.to_string()).or_default() += weight;
}

fn signal_neighbors(graph: &Graph, node: &Node, ignored: &HashSet<String>) -> Option<Signal> {
    let mut votes = HashMap::new();
    let mut total_weight = 0.0;
    let mut refs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for edge in graph
        .edges
        .iter()
        .filter(|e| e.cycle.status != Status::Obsolete)
    {
        let other_id = if edge.from == node.id {
            Some(&edge.to)
        } else if edge.to == node.id {
            Some(&edge.from)
        } else {
            None
        };
        let Some(other_id) = other_id else { continue };
        if other_id == &node.id || ignored.contains(other_id) {
            continue;
        }
        let Some(other) = graph.node(other_id) else {
            continue;
        };
        let Some(domain) = other
            .domain
            .as_deref()
            .filter(|_| other.cycle.status != Status::Obsolete)
        else {
            continue;
        };
        let weight = node_weight(other);
        add_vote(&mut votes, domain, edge.proximity * weight);
        total_weight += weight;
        refs.entry(domain.to_string())
            .or_default()
            .push(other.id.clone());
    }
    let total: f64 = votes.values().sum();
    if total == 0.0 {
        return None;
    }
    let distribution = votes.into_iter().map(|(d, n)| (d, n / total)).collect();
    let reasons = refs
        .into_iter()
        .map(|(d, mut ids)| {
            ids.sort();
            let shown = ids.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            let more = if ids.len() > 3 { ", …" } else { "" };
            (
                d.clone(),
                format!(
                    "{} neighbor{} in {} ({shown}{more})",
                    ids.len(),
                    if ids.len() == 1 { "" } else { "s" },
                    d
                ),
            )
        })
        .collect();
    Some(Signal {
        name: "neighbors",
        distribution,
        force: (total_weight / 2.0).min(1.0),
        reasons,
    })
}

fn task_id(tag: &str) -> Option<&str> {
    tag.strip_prefix("tarefa-")
        .or_else(|| tag.strip_prefix("task-"))
}

fn signal_task(graph: &Graph, node: &Node, ignored: &HashSet<String>) -> Option<Signal> {
    let tags: HashSet<&str> = node.tags.iter().filter_map(|t| task_id(t)).collect();
    if tags.is_empty() {
        return None;
    }
    let mut seen = HashSet::from([node.id.as_str()]);
    let mut votes = HashMap::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut force = 0.0;
    for other in &graph.nodes {
        if !other
            .tags
            .iter()
            .filter_map(|t| task_id(t))
            .any(|t| tags.contains(t))
            || !seen.insert(other.id.as_str())
            || ignored.contains(&other.id)
            || other.domain.is_none()
            || other.cycle.status == Status::Obsolete
        {
            continue;
        }
        let weight = node_weight(other);
        add_vote(&mut votes, other.domain.as_deref().unwrap(), weight);
        *counts.entry(other.domain.clone().unwrap()).or_default() += 1;
        force += weight;
    }
    let total: f64 = votes.values().sum();
    if total == 0.0 {
        return None;
    }
    let distribution = votes.into_iter().map(|(d, n)| (d, n / total)).collect();
    let tag_text = node
        .tags
        .iter()
        .filter(|t| task_id(t).is_some())
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let reasons = counts
        .into_iter()
        .map(|(d, count)| {
            (
                d.clone(),
                format!(
                    "task {tag_text}: {count} node{} in {d}",
                    if count == 1 { "" } else { "s" }
                ),
            )
        })
        .collect();
    Some(Signal {
        name: "task",
        distribution,
        force: (force / 3.0).min(1.0),
        reasons,
    })
}

fn text_terms(value: &str) -> HashSet<String> {
    let stops: HashSet<&str> = STOPS.split_whitespace().collect();
    similarity::radicals(value)
        .into_iter()
        .filter(|r| r.len() >= 4 && !stops.contains(r.as_str()))
        .collect()
}

fn signal_text(node: &Node, schema: &Schema) -> Option<Signal> {
    let domains: Vec<_> = schema
        .domains
        .iter()
        .map(|d| {
            (
                d.id.as_str(),
                text_terms(&format!("{} {}", d.name, d.description)),
            )
        })
        .collect();
    if domains.is_empty() {
        return None;
    }
    let mut df: HashMap<String, usize> = HashMap::new();
    for (_, terms) in &domains {
        for term in terms {
            *df.entry(term.clone()).or_default() += 1;
        }
    }
    let n = domains.len() as f64;
    let idf = |term: &str| (1.0 + n / *df.get(term).unwrap_or(&1) as f64).ln();
    let mut node_text = format!("{} {}", node.title, node.summary);
    for alias in &node.aliases {
        node_text.push(' ');
        node_text.push_str(alias);
    }
    let terms = text_terms(&node_text);
    let mut weights = HashMap::new();
    let mut matches = HashMap::new();
    for (domain, domain_terms) in &domains {
        let common: Vec<_> = domain_terms.intersection(&terms).cloned().collect();
        if !common.is_empty() {
            weights.insert(
                (*domain).to_string(),
                common.iter().map(|t| idf(t)).sum::<f64>(),
            );
            matches.insert((*domain).to_string(), common);
        }
    }
    let total: f64 = weights.values().sum();
    if total == 0.0 {
        return None;
    }
    let distribution = weights
        .iter()
        .map(|(d, n)| (d.clone(), n / total))
        .collect();
    let reasons = matches
        .iter()
        .map(|(d, terms)| {
            let mut terms = terms.clone();
            terms.sort();
            (
                d.clone(),
                format!(
                    "text: {}",
                    terms.iter().take(4).cloned().collect::<Vec<_>>().join(", ")
                ),
            )
        })
        .collect();
    let max_matches = matches.values().map(Vec::len).max().unwrap_or_default();
    Some(Signal {
        name: "text",
        distribution,
        force: (0.25 * max_matches as f64).min(0.5),
        reasons,
    })
}

fn top(distribution: &HashMap<String, f64>) -> Option<String> {
    let mut values: Vec<_> = distribution.iter().collect();
    values.sort_by(|a, b| b.1.total_cmp(a.1).then_with(|| a.0.cmp(b.0)));
    let (first, score) = values.first()?;
    if values
        .get(1)
        .is_some_and(|(_, other)| (**score - **other).abs() < 1e-9)
    {
        None
    } else {
        Some((*first).clone())
    }
}

fn round4(n: f64) -> f64 {
    (n * 10_000.0 + 0.5).floor() / 10_000.0
}

fn infer_with_ignored(
    graph: &Graph,
    node: &Node,
    schema: &Schema,
    ignored: &HashSet<String>,
) -> Inference {
    let ids: Vec<_> = schema.domains.iter().map(|d| d.id.clone()).collect();
    if ids.is_empty() {
        return empty();
    }
    let mut signals = Vec::new();
    if let Some(s) = signal_repo(node, &repo_map(schema)) {
        signals.push(s);
    }
    if let Some(s) = signal_neighbors(graph, node, ignored)
        && s.force > 0.0
    {
        signals.push(s);
    }
    if let Some(s) = signal_task(graph, node, ignored)
        && s.force > 0.0
    {
        signals.push(s);
    }
    if let Some(s) = signal_text(node, schema)
        && s.force > 0.0
    {
        signals.push(s);
    }
    if signals.is_empty() {
        return empty();
    }

    let mut conflict = false;
    let mut conflict_domains = Vec::new();
    let mut prefix = String::new();
    if let (Some(repo), Some(task)) = (
        signals.iter().find(|s| s.name == "repo"),
        signals.iter().find(|s| s.name == "task"),
    ) && let (Some(repo_top), Some(task_top)) =
        (top(&repo.distribution), top(&task.distribution))
        && repo_top != task_top
    {
        if task.force >= 1.0
            && task
                .distribution
                .get(&task_top)
                .copied()
                .unwrap_or_default()
                >= TASK_WIN_THRESHOLD
        {
            prefix = format!(
                "{} diverges; ",
                repo.reasons.get(&repo_top).cloned().unwrap_or_default()
            );
            signals.retain(|s| s.name != "repo");
        } else {
            conflict = true;
            conflict_domains = vec![repo_top, task_top];
        }
    }

    let denominator: f64 = signals
        .iter()
        .map(|s| WEIGHTS.iter().find(|(n, _)| *n == s.name).unwrap().1)
        .sum();
    let confidence: HashMap<String, f64> = ids
        .iter()
        .map(|id| {
            let sum = signals
                .iter()
                .map(|s| {
                    let weight = WEIGHTS.iter().find(|(n, _)| *n == s.name).unwrap().1;
                    weight * s.distribution.get(id).copied().unwrap_or_default() * s.force
                })
                .sum::<f64>()
                / denominator;
            (id.clone(), sum)
        })
        .collect();
    let mut ordered = ids.clone();
    ordered.sort_by(|a, b| {
        confidence[b].total_cmp(&confidence[a]).then_with(|| {
            ids.iter()
                .position(|x| x == a)
                .cmp(&ids.iter().position(|x| x == b))
        })
    });
    let make_candidate = |id: &String| {
        let reason = signals
            .iter()
            .filter_map(|s| {
                s.distribution
                    .get(id)
                    .filter(|v| **v > 0.0)
                    .and_then(|_| s.reasons.get(id))
            })
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        DomainCandidate {
            domain: id.clone(),
            confidence: round4(confidence[id]),
            reason: format!("{prefix}{reason}"),
        }
    };
    let chosen: Vec<String> = if conflict {
        let mut ds = conflict_domains;
        ds.sort_by_key(|d| ordered.iter().position(|x| x == d).unwrap_or(usize::MAX));
        ds
    } else {
        ordered
            .iter()
            .take(2)
            .filter(|d| round4(confidence[*d]) >= SUGGESTION_THRESHOLD)
            .cloned()
            .collect()
    };
    let candidates: Vec<_> = chosen.iter().map(make_candidate).collect();
    let second = ordered.get(1).map(|d| confidence[d]).unwrap_or_default();
    let applied = candidates.first().filter(|_| {
        !conflict
            && round4(confidence[&ordered[0]]) >= CONFIDENCE_THRESHOLD
            && round4(confidence[&ordered[0]] - second) >= MARGIN_THRESHOLD
    });
    let signals_used = signals.iter().map(|s| s.name.to_string()).collect();
    match applied {
        Some(candidate) => Inference {
            domain: Some(candidate.domain.clone()),
            confidence: candidate.confidence,
            reason: Some(candidate.reason.clone()),
            candidates,
            signals: signals_used,
            conflict,
        },
        None => Inference {
            domain: None,
            confidence: 0.0,
            reason: None,
            candidates,
            signals: signals_used,
            conflict,
        },
    }
}

pub fn infer(graph: &Graph, node: &Node, schema: &Schema) -> Inference {
    infer_with_ignored(graph, node, schema, &HashSet::new())
}

/// Read-only domain candidates; nodes explicitly left unclassified are never suggested.
pub fn suggest(graph: &Graph, node: &Node, schema: &Schema) -> Vec<DomainCandidate> {
    if eligible(node) {
        infer(graph, node, schema).candidates
    } else {
        Vec::new()
    }
}

/// Applies domain inference in deterministic passes. Newly classified nodes do not influence
/// other candidates from this same run.
pub fn infer_batch(graph: &mut Graph, ctx: &Ctx) -> crate::Result<BatchInference> {
    if ctx.schema.domains.is_empty() {
        return Err(KgError::new(
            "DOMINIOS_AUSENTES",
            "the schema does not define 'domains'; there is nothing to infer",
        )
        .at("domains")
        .hint(
            "define the domain vocabulary in schema.json (and 'repos' for the strongest signal)",
        ));
    }

    let mut classified = Vec::new();
    let mut ignored = HashSet::new();
    for _ in 0..5 {
        let ids: Vec<String> = graph
            .nodes
            .iter()
            .filter(|node| eligible(node))
            .map(|node| node.id.clone())
            .collect();
        let found: Vec<(String, Inference)> = ids
            .into_iter()
            .filter_map(|id| {
                let node = graph.node(&id)?;
                let result = infer_with_ignored(graph, node, ctx.schema, &ignored);
                if result.domain.is_some() {
                    Some((id, result))
                } else {
                    None
                }
            })
            .collect();
        if found.is_empty() {
            break;
        }

        for (id, result) in found {
            let domain = result.domain.expect("classified result has a domain");
            let node = graph.node_mut(&id).expect("collected from the graph");
            node.domain = Some(domain.clone());
            node.domain_origin = Some(crate::model::DomainOrigin::Inferred);
            crate::ops::touch(&mut node.provenance, ctx);
            ignored.insert(id.clone());
            classified.push(Classified {
                id,
                domain,
                confidence: result.confidence,
                reason: result.reason.unwrap_or_default(),
            });
        }
    }
    classified.sort_by(|a, b| a.id.cmp(&b.id));
    let mut unclassified: Vec<_> = graph
        .nodes
        .iter()
        .filter(|node| eligible(node))
        .map(|node| Unclassified {
            id: node.id.clone(),
            candidates: infer_with_ignored(graph, node, ctx.schema, &ignored).candidates,
        })
        .collect();
    unclassified.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(BatchInference {
        classified,
        unclassified,
    })
}

/// Applies an inferred domain only when no explicit classification has been chosen.
pub fn apply_inference(graph: &Graph, node: &mut Node, schema: &Schema) -> Inference {
    if !eligible(node) {
        return empty();
    }
    let result = infer(graph, node, schema);
    if let Some(domain) = &result.domain {
        node.domain = Some(domain.clone());
        node.domain_origin = Some(crate::model::DomainOrigin::Inferred);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Actor, Cycle, DomainOrigin, Provenance, Source, SourceKind, ops::Ctx, schema::Domain, time,
    };
    use serde_json::json;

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
    fn repository_signal_applies_domain_but_explicit_none_stays_unclassified() {
        let mut schema = Schema::default();
        let mut domain = Domain {
            id: "wallet".into(),
            name: "Wallet".into(),
            description: "payment balance".into(),
            extra: Default::default(),
        };
        domain.extra.insert("repos".into(), json!(["wallet-api"]));
        schema.domains.push(domain);
        let mut n = node("concept:wallet", "Something", "Other facts");
        n.sources.push(Source {
            kind: SourceKind::Code,
            repo: Some("wallet-api".into()),
            path: None,
            lines: None,
            url: None,
            reference: None,
            hash: None,
            commit: None,
            uncommitted: false,
            at: None,
        });
        let result = apply_inference(&Graph::default(), &mut n, &schema);
        assert_eq!(n.domain.as_deref(), Some("wallet"));
        assert_eq!(n.domain_origin, Some(DomainOrigin::Inferred));
        assert_eq!(result.signals, ["repo"]);
        n.domain = None;
        n.domain_origin = Some(DomainOrigin::None);
        assert_eq!(
            apply_inference(&Graph::default(), &mut n, &schema).domain,
            None
        );
    }

    #[test]
    fn extracted_and_obsolete_nodes_are_not_classified() {
        let mut schema = Schema::default();
        let mut domain = Domain {
            id: "wallet".into(),
            name: "Wallet".into(),
            description: "payment balance".into(),
            extra: Default::default(),
        };
        domain.extra.insert("repos".into(), json!(["wallet-api"]));
        schema.domains.push(domain);

        for (tag, status) in [
            (Some("extraido"), Status::Active),
            (Some("extracted"), Status::Active),
            (None, Status::Obsolete),
        ] {
            let mut n = node("concept:wallet", "Something", "Other facts");
            n.sources.push(Source {
                kind: SourceKind::Code,
                repo: Some("wallet-api".into()),
                path: None,
                lines: None,
                url: None,
                reference: None,
                hash: None,
                commit: None,
                uncommitted: false,
                at: None,
            });
            if let Some(tag) = tag {
                n.tags.push(tag.into());
            }
            n.cycle.status = status;
            assert_eq!(
                apply_inference(&Graph::default(), &mut n, &schema).domain,
                None
            );
            assert_eq!(n.domain, None);
        }
    }

    #[test]
    fn task_conflict_is_not_silently_overruled_by_repository() {
        let mut schema = Schema::default();
        let mut repo_domain = Domain {
            id: "repo-domain".into(),
            name: "Repo".into(),
            description: String::new(),
            extra: Default::default(),
        };
        repo_domain.extra.insert("repos".into(), json!(["repo"]));
        schema.domains = vec![
            repo_domain,
            Domain {
                id: "task-domain".into(),
                name: "Task".into(),
                description: String::new(),
                extra: Default::default(),
            },
        ];
        let mut target = node("concept:target", "Miscellaneous", "No useful match");
        target.sources.push(Source {
            kind: SourceKind::Code,
            repo: Some("repo".into()),
            path: None,
            lines: None,
            url: None,
            reference: None,
            hash: None,
            commit: None,
            uncommitted: false,
            at: None,
        });
        target.tags.push("tarefa-t1".into());
        let mut a = node("concept:a", "A", "A");
        a.domain = Some("task-domain".into());
        a.tags.push("tarefa-t1".into());
        let mut b = a.clone();
        b.id = "concept:b".into();
        let result = infer(
            &Graph {
                nodes: vec![a, b],
                ..Default::default()
            },
            &target,
            &schema,
        );
        assert!(result.conflict);
        assert_eq!(result.domain, None);
        assert_eq!(result.candidates.len(), 2);
    }

    #[test]
    fn batch_inference_is_order_independent_and_does_not_cascade() {
        let mut schema = Schema::default();
        let mut wallet = Domain {
            id: "wallet".into(),
            name: "Wallet".into(),
            description: "payment balance".into(),
            extra: Default::default(),
        };
        wallet.extra.insert("repos".into(), json!(["wallet-repo"]));
        schema.domains.push(wallet);
        let root = tempfile::tempdir().unwrap();
        let now = time::parse("2026-01-01T00:00:00Z").unwrap();
        let ctx = Ctx {
            schema: &schema,
            root: root.path(),
            now,
            actor: Actor::new("maintenance", Some("session-1".into())),
            secret_confirmed: false,
        };

        let mut members: Vec<_> = (0..6)
            .map(|i| {
                let mut n = node(
                    &format!("concept:wallet-{i}"),
                    "Miscellaneous",
                    "No text signal",
                );
                n.tags.push("tarefa-x".into());
                n.sources.push(Source {
                    kind: SourceKind::Code,
                    repo: Some("wallet-repo".into()),
                    path: None,
                    lines: None,
                    url: None,
                    reference: None,
                    hash: None,
                    commit: None,
                    uncommitted: false,
                    at: None,
                });
                n
            })
            .collect();
        let mut target = node("concept:target", "Miscellaneous", "No text signal");
        target.tags.push("tarefa-x".into());
        members.push(target);
        let mut graph = Graph {
            nodes: members,
            ..Default::default()
        };
        let original_cycle = graph.node("concept:wallet-0").unwrap().cycle.clone();

        let result = infer_batch(&mut graph, &ctx).unwrap();
        assert_eq!(result.classified.len(), 6);
        assert_eq!(
            result
                .unclassified
                .iter()
                .map(|n| n.id.as_str())
                .collect::<Vec<_>>(),
            ["concept:target"]
        );
        assert_eq!(graph.node("concept:target").unwrap().domain, None);
        assert_eq!(
            graph.node("concept:wallet-0").unwrap().domain.as_deref(),
            Some("wallet")
        );
        assert_eq!(
            graph
                .node("concept:wallet-0")
                .unwrap()
                .provenance
                .updated_by
                .as_deref(),
            Some("maintenance")
        );
        assert_eq!(
            graph.node("concept:wallet-0").unwrap().cycle,
            original_cycle
        );
    }

    #[test]
    fn suggestions_and_repository_mapping_validation_respect_existing_choices() {
        let mut schema = Schema::default();
        let mut domain = Domain {
            id: "wallet".into(),
            name: "Wallet".into(),
            description: "payment balance".into(),
            extra: Default::default(),
        };
        domain.extra.insert("repos".into(), json!(["wallet-repo"]));
        schema.domains.push(domain);
        schema
            .extra
            .insert("reposSemDominio".into(), json!(["ignored-repo"]));
        schema
            .extra
            .insert("reposWithoutDomain".into(), json!(["canonical-exempt"]));
        assert!(repos_without_domain(&schema).contains("canonical-exempt"));
        let mut candidate = node("concept:candidate", "Balance", "payment balance");
        assert!(!suggest(&Graph::default(), &candidate, &schema).is_empty());
        candidate.domain_origin = Some(DomainOrigin::None);
        assert!(suggest(&Graph::default(), &candidate, &schema).is_empty());

        let mut invalid = schema.clone();
        invalid.extra.remove("reposWithoutDomain");
        invalid.extra.insert(
            "reposSemDominio".into(),
            json!(["wallet-repo", "wallet-repo"]),
        );
        assert_eq!(repository_errors(&invalid).len(), 3);
        invalid
            .extra
            .insert("reposWithoutDomain".into(), json!(["wallet-repo"]));
        assert!(!repository_errors(&invalid).is_empty());

        let mut graph = Graph::default();
        for id in ["concept:a", "concept:b"] {
            let mut n = node(id, "A", "A");
            n.sources.push(Source {
                kind: SourceKind::Code,
                repo: Some("unmapped-repo".into()),
                path: None,
                lines: None,
                url: None,
                reference: None,
                hash: None,
                commit: None,
                uncommitted: false,
                at: None,
            });
            n.sources.push(n.sources[0].clone());
            graph.nodes.push(n);
        }
        assert_eq!(
            unmapped_repositories(&graph, &schema),
            BTreeMap::from([("unmapped-repo".into(), 2)])
        );
    }

    #[test]
    fn text_signal_uses_its_own_stop_words() {
        assert!(text_terms("that").contains("that"));
    }
}
