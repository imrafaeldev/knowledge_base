//! Derived groups and evidence checks. No new graph entities or lifecycle writes.
use std::collections::{BTreeMap, BTreeSet, HashSet};

use kg_core::{Graph, Status, lifecycle::effective_status, time::Timestamp};
use serde_json::{Value, json};

/// Only explicit opposite obligations with the same subject and predicate.
/// Keep numbers, punctuation, identifiers and version qualifiers intact.
fn obligation(summary: &str) -> Option<(String, bool)> {
    let sentence = summary.trim().trim_end_matches('.').trim();
    if sentence.contains(['\n', ';']) {
        return None;
    }
    for (negative, positive) in [
        (" MUST NOT ", " MUST "),
        (" NÃO DEVE ", " DEVE "),
        (" must not ", " must "),
        (" não deve ", " deve "),
        (" nao deve ", " deve "),
    ] {
        if let Some((subject, predicate)) = sentence.split_once(negative) {
            return Some((format!("{subject}{positive}{predicate}"), true));
        }
    }
    [" must ", " deve ", " MUST ", " DEVE "]
        .iter()
        .any(|word| sentence.contains(word))
        .then(|| (sentence.to_string(), false))
}

/// Quarantine both sides only in the read projection. A change of wording or
/// scope automatically removes this signal. Keep review work bounded for duplicates.
pub(crate) fn contradictions(graph: &Graph, now: Timestamp) -> BTreeMap<String, String> {
    let mut claims = BTreeMap::new();
    for node in &graph.nodes {
        // Expiry is not a resolution. Keep the other side blocked until
        // correction, explicit retirement or a verified distinction of scope.
        if effective_status(&node.cycle, now) == Status::Obsolete {
            continue;
        }
        let Some((claim, negative)) = obligation(&node.summary) else {
            continue;
        };
        let mut scope: Vec<_> = node
            .tags
            .iter()
            .filter(|t| !t.starts_with("task-"))
            .collect();
        scope.sort_unstable();
        let sides = claims
            .entry((&node.kind, &node.domain, scope, claim))
            .or_insert_with(|| [Vec::new(), Vec::new()]);
        sides[usize::from(negative)].push(&node.id);
    }
    let mut conflicts = BTreeMap::new();
    for [mut yes, mut no] in claims.into_values() {
        if yes.is_empty() || no.is_empty() {
            continue;
        }
        yes.sort_unstable();
        no.sort_unstable();
        for id in &yes {
            conflicts.insert((*id).clone(), no[0].clone());
        }
        for id in &no {
            conflicts.insert((*id).clone(), yes[0].clone());
        }
    }
    conflicts
}

pub(crate) fn quarantine(
    graph: &mut Graph,
    now: Timestamp,
    schema: &kg_core::Schema,
) -> BTreeMap<String, String> {
    let conflicts = contradictions(graph, now);
    propagate(graph, &conflicts, schema);
    conflicts
}

fn propagate(graph: &mut Graph, conflicts: &BTreeMap<String, String>, schema: &kg_core::Schema) {
    if conflicts.is_empty() {
        return;
    }
    let mut origins = Vec::new();
    for n in &mut graph.nodes {
        if let Some(other) = conflicts.get(&n.id) {
            n.cycle.status = Status::Suspect;
            n.cycle
                .divergences
                .push(format!("possible contradiction: {other}"));
            // Use the evidence version time, not the read time, to keep ETags stable.
            origins.push((
                n.id.clone(),
                n.provenance.updated_at.unwrap_or(n.cycle.created_at),
            ));
        }
    }
    for (origin, at) in origins {
        kg_core::lifecycle::propagate_suspicion(
            graph,
            &origin,
            schema,
            at,
            &kg_core::Actor::default(),
            kg_core::SuspicionCause::Contradiction,
            true,
        );
    }
}

/// Shared prerequisites or contracts, never untyped association or pure co-occurrence.
fn clusters(g: &Graph, now: Timestamp) -> BTreeMap<String, BTreeSet<&str>> {
    let active: HashSet<_> = g
        .nodes
        .iter()
        .filter(|n| effective_status(&n.cycle, now) == Status::Active)
        .map(|n| n.id.as_str())
        .collect();
    let mut groups = BTreeMap::new();
    for edge in &g.edges {
        if matches!(
            edge.kind.as_str(),
            "depends-on" | "implements" | "consumes" | "part-of" | "calls"
        ) && edge.from != edge.to
            && effective_status(&edge.cycle, now) == Status::Active
            && active.contains(edge.from.as_str())
            && active.contains(edge.to.as_str())
        {
            groups
                .entry(format!("@{}/{}", edge.kind, edge.to))
                .or_insert_with(BTreeSet::new)
                .insert(edge.from.as_str());
        }
    }
    groups
}

pub(crate) fn emerging(g: &Graph, now: Timestamp) -> Vec<Value> {
    let mut groups: Vec<_> = clusters(g, now)
        .into_iter()
        .filter(|(_, ids)| ids.len() >= 3)
        .collect();
    groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    groups
        .into_iter()
        .take(12)
        .map(|(group, ids)| json!({"group":group,"members":ids.len()}))
        .collect()
}

pub(crate) fn select_cluster(g: &mut Graph, group: &str, now: Timestamp) {
    let ids: HashSet<String> = clusters(g, now)
        .remove(group)
        .unwrap_or_default()
        .into_iter()
        .map(str::to_owned)
        .collect();
    let anchor = group.split_once('/').map(|(_, id)| id);
    g.nodes
        .retain(|n| ids.contains(&n.id) || (!ids.is_empty() && Some(n.id.as_str()) == anchor));
}

impl crate::Kg {
    /// Read model only. Writers must always load the raw graph so a transient
    /// dispute never becomes a persisted edit or review.
    pub async fn evidence_graph(&self, project: &str) -> crate::Result<(Graph, i64)> {
        let (mut graph, revision) = self.graph(project).await?;
        let conflicts = contradictions(&graph, kg_core::time::now());
        if !conflicts.is_empty() {
            propagate(&mut graph, &conflicts, &self.schema(project).await?);
        }
        Ok((graph, revision))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opposing_modals_preserve_version_and_negative_scope() {
        assert_eq!(
            obligation("A API v2 não deve aceitar X."),
            Some(("A API v2 deve aceitar X".into(), true))
        );
        assert_eq!(
            obligation("A API v2 deve aceitar X."),
            Some(("A API v2 deve aceitar X".into(), false))
        );
        assert_ne!(
            obligation("A API v2 deve aceitar X."),
            obligation("A API v3 deve aceitar X.")
        );
        assert_eq!(obligation("A API talvez aceite X."), None);
    }
}
