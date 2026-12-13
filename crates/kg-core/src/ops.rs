//! Graph operations (port of the core of the legacy `modelo.py`).
//!
//! Each operation mutates an in-memory [`Graph`]; the engine diffs it and commits the result.
//! Merge and retype live in `merge`; this module owns graph writes and their safety checks.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::lifecycle;
use crate::model::*;
use crate::schema::Schema;
use crate::sources;
use crate::text;
use crate::time::Timestamp;
use crate::{KgError, Result, aliases, domains, measurements, secrets, similarity, tasks};

static NODE_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9-]+:[a-z0-9]+(?:-[a-z0-9]+)*$").unwrap());
pub const MAX_ALIASES: usize = 12;

/// Context shared by every operation of one request.
pub struct Ctx<'a> {
    pub schema: &'a Schema,
    /// Directory local sources resolve against.
    pub root: &'a Path,
    pub now: Timestamp,
    pub actor: Actor,
    pub secret_confirmed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewNode {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub details: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub no_domain: bool,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub distinct_from: Vec<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodePatch {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub details: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub remove_tags: Vec<String>,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub remove_sources: Vec<Source>,
    pub domain: Option<String>,
    #[serde(default)]
    pub remove_domain: bool,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub remove_aliases: Vec<String>,
    #[serde(default)]
    pub distinct_from: Vec<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewEdge {
    pub from: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub to: String,
    pub description: String,
    pub proximity: Option<f64>,
    #[serde(default)]
    pub sources: Vec<Source>,
    pub note: Option<String>,
}

pub fn touch(p: &mut Provenance, ctx: &Ctx) {
    p.updated_by = Some(
        ctx.actor
            .by
            .clone()
            .unwrap_or_else(|| UNKNOWN_AUTHOR.into()),
    );
    p.updated_at = Some(ctx.now);
    p.update_session = ctx.actor.session.clone();
}

pub fn new_provenance(ctx: &Ctx) -> Provenance {
    Provenance {
        created_by: ctx
            .actor
            .by
            .clone()
            .unwrap_or_else(|| UNKNOWN_AUTHOR.into()),
        session: ctx.actor.session.clone(),
        ..Provenance::default()
    }
}

/// Aliases trimmed, without repeats (accent/case-insensitive) and without the title itself.
pub fn clean_aliases(values: &[String], title: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::from([text::key(title)]);
    let mut out = Vec::new();
    for a in values {
        let a = text::squash(a);
        if !a.is_empty() && seen.insert(text::key(&a)) {
            out.push(a);
        }
    }
    out
}

/// Validates the fields every node must have.
pub fn validate_node_fields(node: &Node, schema: &Schema) -> Result<()> {
    if !NODE_ID.is_match(&node.id) {
        return Err(KgError::invalid(format!(
            "invalid id: {:?} (format <type>:<kebab-case-slug>)",
            node.id
        ))
        .at("id"));
    }
    if !schema.node_types.contains(&node.kind) {
        return Err(
            KgError::invalid(format!("unknown node type: {:?}", node.kind))
                .at("type")
                .hint(format!("valid: {}", schema.node_types.join(", "))),
        );
    }
    if !node.id.starts_with(&format!("{}:", node.kind)) {
        return Err(KgError::invalid(format!(
            "id {:?} must start with the type '{}:'",
            node.id, node.kind
        ))
        .at("id"));
    }
    if node.title.trim().is_empty() {
        return Err(KgError::invalid("a node needs a 'title'").at("title"));
    }
    let summary = node.summary.trim();
    if summary.is_empty() {
        return Err(KgError::invalid("a node needs a 'summary'").at("summary"));
    }
    let len = summary.chars().count();
    if len > schema.max_summary {
        return Err(KgError::invalid(format!(
            "summary has {len} characters; max {}",
            schema.max_summary
        ))
        .at("summary")
        .hint("move the rest to 'details'"));
    }
    if node.sources.is_empty() {
        return Err(KgError::invalid("a node needs at least one source").at("sources"));
    }
    if node.aliases.len() > MAX_ALIASES {
        return Err(
            KgError::invalid(format!("{} aliases; max {MAX_ALIASES}", node.aliases.len()))
                .at("aliases"),
        );
    }
    let mut seen = std::collections::HashSet::new();
    for a in &node.aliases {
        let n = a.trim().chars().count();
        if !(2..=80).contains(&n) {
            return Err(
                KgError::invalid(format!("alias {a:?} has {n} characters; use 2 to 80"))
                    .at("aliases"),
            );
        }
        if !seen.insert(text::key(a)) {
            return Err(KgError::invalid(format!("repeated alias: {a:?}")).at("aliases"));
        }
    }
    if let Some(d) = &node.domain
        && !schema.has_domain(d)
    {
        let valid: Vec<&str> = schema.domains.iter().map(|d| d.id.as_str()).collect();
        return Err(KgError::invalid(format!("unknown domain: {d:?}"))
            .at("domain")
            .hint(format!(
                "valid: {}",
                if valid.is_empty() {
                    "(none in the schema)".into()
                } else {
                    valid.join(", ")
                }
            )));
    }
    Ok(())
}

fn normalize_sources(ctx: &Ctx, list: &[Source], path: &str) -> Result<Vec<Source>> {
    list.iter()
        .enumerate()
        .map(|(i, s)| {
            sources::normalize(ctx.root, s, ctx.now).map_err(|e| e.within(&format!("{path}[{i}]")))
        })
        .collect()
}

// An omitted evidence date on replay must not turn "now" into a new fact.
fn merge_input_sources(ctx: &Ctx, existing: &[Source], input: &[Source]) -> Result<Vec<Source>> {
    let mut normalized = normalize_sources(ctx, input, "sources")?;
    for (raw, source) in input.iter().zip(&mut normalized) {
        if raw.at.is_none() && source.at.is_some()
            && let Some(previous) = existing.iter().find(|s| s.key() == source.key())
        {
            source.at = previous.at;
        }
    }
    Ok(sources::merge(existing, &normalized))
}

pub fn add_node(graph: &mut Graph, input: NewNode, ctx: &Ctx) -> Result<Node> {
    Ok(add_node_with_report(graph, input, ctx)?.node)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddNodeOutcome {
    #[serde(flatten)]
    pub node: Node,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub possible_duplicates: Vec<similarity::Candidate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain_inferred: Option<domains::DomainCandidate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domain_suggested: Vec<domains::DomainCandidate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases_suggested: Vec<aliases::AliasSuggestion>,
}

pub fn add_node_with_report(
    graph: &mut Graph,
    input: NewNode,
    ctx: &Ctx,
) -> Result<AddNodeOutcome> {
    let id = match input.id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => id.to_string(),
        None => format!("{}:{}", input.kind, text::slugify(&input.title)),
    };
    if graph.node(&id).is_some() {
        return Err(KgError::conflict(format!("node {id:?} already exists"))
            .at("id")
            .hint("use update_node instead"));
    }
    if input.domain.is_some() && input.no_domain {
        return Err(KgError::invalid("use domain or noDomain, not both").at("domain"));
    }
    let title = input.title.trim().to_string();
    let (aliases, alias_origin) = aliases::apply(&title, None, &input.aliases, &[]);
    let mut node = Node {
        id: id.clone(),
        kind: input.kind.clone(),
        aliases,
        title,
        summary: input.summary.trim().to_string(),
        details: input
            .details
            .clone()
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty()),
        tags: text::tags(&input.tags),
        sources: input.sources.clone(),
        domain: input.domain.as_deref().map(str::trim).map(str::to_string),
        domain_origin: if input.domain.is_some() {
            Some(DomainOrigin::Declared)
        } else if input.no_domain {
            Some(DomainOrigin::None)
        } else {
            None
        },
        alias_origin,
        rejected_aliases: Vec::new(),
        distinct_from: Vec::new(),
        cycle: lifecycle::new_cycle(ctx.schema, ctx.now),
        provenance: new_provenance(ctx),
        extra: Default::default(),
    };
    validate_node_fields(&node, ctx.schema)?;
    let mut sensitive =
        serde_json::to_value(&input).map_err(|e| KgError::invalid(e.to_string()))?;
    if let Some(obj) = sensitive.as_object_mut() {
        obj.remove("sources");
    }
    secrets::require_confirmation(&sensitive, ctx.secret_confirmed, &format!("node {id}"))?;
    for source in &input.sources {
        secrets::require_confirmation(
            &serde_json::to_value(source).unwrap_or_default(),
            ctx.secret_confirmed,
            &format!("source for node {id}"),
        )?;
    }
    let mut distinct_from = Vec::new();
    for other in &input.distinct_from {
        let other = other.trim();
        if other.is_empty() {
            continue;
        }
        if other == id {
            return Err(
                KgError::invalid("a node cannot be distinct from itself").at("distinctFrom")
            );
        }
        if graph.node(other).is_none() {
            return Err(KgError::not_found(format!(
                "distinctFrom references a missing node: {other:?}"
            ))
            .at("distinctFrom")
            .hint("use ids of existing nodes"));
        }
        if !distinct_from.iter().any(|x| x == other) {
            distinct_from.push(other.to_string());
        }
    }
    let note = input.note.as_deref().unwrap_or_default().trim();
    if !distinct_from.is_empty() && note.is_empty() {
        return Err(KgError::new(
            "DISTINCAO_SEM_NOTA",
            "distinctFrom requires a note explaining how the facts differ",
        )
        .at("note")
        .hint("state the difference, e.g. another service or another date"));
    }
    let candidates =
        similarity::candidates(graph, &node, similarity::WARNING_THRESHOLD, &distinct_from);
    let strong: Vec<_> = candidates
        .iter()
        .filter(|c| c.similarity >= similarity::REJECT_THRESHOLD)
        .collect();
    if !strong.is_empty() {
        let ids = strong.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        let summary = strong
            .iter()
            .map(|c| format!("{} ({:.3})", c.id, c.similarity))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(KgError::new("NO_PROVAVEL_DUPLICADO", format!("node {id:?} likely duplicates {summary}; nothing was written"))
            .at("title")
            .hint(format!("update the existing node or retry with distinctFrom={ids:?} and a note explaining the difference"))
            .with("candidates", serde_json::json!(candidates)));
    }
    node.sources = sources::merge(&[], &normalize_sources(ctx, &input.sources, "sources")?);
    node.distinct_from = distinct_from.clone();
    if !distinct_from.is_empty() {
        let message = format!("distinct from {}: {note}", distinct_from.join(", "));
        lifecycle::record_history(
            &mut node.cycle,
            ctx.schema,
            ctx.now,
            HistoryKind::Created,
            &ctx.actor,
            Some(&message),
        );
        for other_id in &distinct_from {
            let other = graph.node_mut(other_id).expect("validated above");
            if !other.distinct_from.contains(&id) {
                other.distinct_from.push(id.clone());
            }
            lifecycle::record_history(
                &mut other.cycle,
                ctx.schema,
                ctx.now,
                HistoryKind::Distinct,
                &ctx.actor,
                Some(&message),
            );
            touch(&mut other.provenance, ctx);
        }
    }
    let inferred = if domains::eligible(&node) {
        Some(domains::infer(graph, &node, ctx.schema))
    } else {
        None
    };
    if let Some(domain) = inferred.as_ref().and_then(|result| result.domain.as_ref()) {
        node.domain = Some(domain.clone());
        node.domain_origin = Some(DomainOrigin::Inferred);
    }
    graph.nodes.push(node.clone());
    let domain_inferred = inferred.as_ref().and_then(|result| {
        result.domain.as_ref().and_then(|domain| {
            result
                .candidates
                .iter()
                .find(|c| &c.domain == domain)
                .cloned()
        })
    });
    let aliases_suggested = aliases::suggested(&node.title, &node.aliases, &ctx.schema.synonyms);
    let warnings = sources::source_warnings(&node.sources, Some(ctx.root));
    Ok(AddNodeOutcome {
        node,
        warnings,
        possible_duplicates: candidates,
        domain_inferred,
        domain_suggested: inferred
            .filter(|result| result.domain.is_none())
            .map(|result| result.candidates)
            .unwrap_or_default(),
        aliases_suggested,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateOutcome {
    pub node: Node,
    pub changed: bool,
    pub propagated: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases_suggested: Vec<aliases::AliasSuggestion>,
}

fn remove_sources(current: &[Source], remove: &[Source], id: &str) -> Result<Vec<Source>> {
    let ref_of = |s: &Source| {
        (
            s.kind,
            s.repo.clone(),
            s.path.clone(),
            s.url.clone(),
            s.reference.clone(),
        )
    };
    let matches = |s: &Source, target: &Source| {
        ref_of(s) == ref_of(target) && (target.lines.is_none() || s.lines == target.lines)
    };
    let left: Vec<Source> = current
        .iter()
        .filter(|s| !remove.iter().any(|r| matches(s, r)))
        .cloned()
        .collect();
    if let Some(missing) = remove
        .iter()
        .find(|r| !current.iter().any(|s| matches(s, r)))
    {
        return Err(KgError::not_found(format!(
            "source not found on node {id}: {}",
            missing.label()
        ))
        .at("removeSources"));
    }
    if left.is_empty() {
        return Err(
            KgError::invalid(format!("node {id} would have no sources left"))
                .at("removeSources")
                .hint("add the new source before removing the old one"),
        );
    }
    Ok(left)
}

/// Updates a node. Content changes count as a `changed` review and propagate suspicion to
/// dependents; changing only domain or aliases does neither.
pub fn update_node(
    graph: &mut Graph,
    id: &str,
    patch: NodePatch,
    ctx: &Ctx,
) -> Result<UpdateOutcome> {
    let current = graph
        .node(id)
        .ok_or_else(|| KgError::not_found(format!("node not found: {id:?}")).at("id"))?
        .clone();
    let mut sensitive =
        serde_json::to_value(&patch).map_err(|e| KgError::invalid(e.to_string()))?;
    if let Some(obj) = sensitive.as_object_mut() {
        obj.remove("sources");
    }
    secrets::require_confirmation(&sensitive, ctx.secret_confirmed, &format!("node {id}"))?;
    for source in patch.sources.iter().chain(patch.remove_sources.iter()) {
        secrets::require_confirmation(
            &serde_json::to_value(source).unwrap_or_default(),
            ctx.secret_confirmed,
            &format!("source for node {id}"),
        )?;
    }
    let mut next = current.clone();
    if let Some(v) = &patch.title {
        next.title = v.trim().to_string();
    }
    if let Some(v) = &patch.summary {
        next.summary = v.trim().to_string();
    }
    if let Some(v) = &patch.details {
        next.details = Some(v.trim().to_string()).filter(|d| !d.is_empty());
    }
    if !patch.tags.is_empty() {
        next.tags = text::tags(current.tags.iter().chain(text::tags(&patch.tags).iter()));
    }
    if !patch.remove_tags.is_empty() {
        let remove = text::tags(&patch.remove_tags);
        next.tags.retain(|t| !remove.contains(t));
    }
    if !patch.sources.is_empty() {
        next.sources = merge_input_sources(ctx, &current.sources, &patch.sources)?;
    }
    if !patch.remove_sources.is_empty() {
        next.sources = remove_sources(&next.sources, &patch.remove_sources, id)?;
    }
    if patch.remove_domain {
        next.domain = None;
        next.domain_origin = Some(DomainOrigin::None);
    } else if let Some(d) = patch.domain.as_deref().map(str::trim) {
        // re-sending the same domain does not promote inferred → declared
        if Some(d) != current.domain.as_deref() {
            next.domain = Some(d.to_string());
            next.domain_origin = Some(DomainOrigin::Declared);
        }
    }
    let mut aliases: Vec<String> = current
        .aliases
        .iter()
        .chain(patch.aliases.iter())
        .cloned()
        .collect();
    if !patch.remove_aliases.is_empty() {
        let remove: Vec<String> = patch.remove_aliases.iter().map(|a| text::key(a)).collect();
        aliases.retain(|a| !remove.contains(&text::key(a)));
        // removal is remembered: the term is not generated again for this node
        let mut rejected: Vec<String> = next
            .rejected_aliases
            .iter()
            .cloned()
            .chain(remove)
            .collect();
        rejected.sort();
        rejected.dedup();
        next.rejected_aliases = rejected;
    }
    next.aliases = clean_aliases(&aliases, &next.title);
    let generated = aliases::apply(
        &next.title,
        Some(&current.title),
        &next.aliases,
        &next.rejected_aliases,
    );
    next.aliases = generated.0;
    next.alias_origin.extend(generated.1);
    let keys: Vec<String> = next.aliases.iter().map(|a| text::key(a)).collect();
    next.alias_origin
        .retain(|a, _| keys.contains(&text::key(a)));
    let mut declared_distinct = Vec::new();
    for other in &patch.distinct_from {
        let other = other.trim();
        if other.is_empty() {
            continue;
        }
        if other == id {
            return Err(
                KgError::invalid("a node cannot be distinct from itself").at("distinctFrom")
            );
        }
        if graph.node(other).is_none() {
            return Err(KgError::not_found(format!(
                "distinctFrom references a missing node: {other:?}"
            ))
            .at("distinctFrom")
            .hint("use ids of existing nodes"));
        }
        if !declared_distinct.contains(&other.to_string()) {
            declared_distinct.push(other.to_string());
        }
    }
    let note = patch.note.as_deref().unwrap_or_default().trim();
    if !declared_distinct.is_empty() && note.is_empty() {
        return Err(KgError::new(
            "DISTINCAO_SEM_NOTA",
            "distinctFrom requires a note explaining how the facts differ",
        )
        .at("note"));
    }
    for other_id in &declared_distinct {
        if !next.distinct_from.contains(other_id) {
            next.distinct_from.push(other_id.clone());
            lifecycle::record_history(
                &mut next.cycle,
                ctx.schema,
                ctx.now,
                HistoryKind::Distinct,
                &ctx.actor,
                Some(&format!("distinct from {other_id}: {note}")),
            );
        }
    }
    validate_node_fields(&next, ctx.schema)?;

    let content_changed = next.title != current.title
        || next.summary != current.summary
        || next.details != current.details;
    // Organizing or attaching evidence is not a semantic review. In particular, adding
    // a task tag must never clear quarantine or invalidate unrelated dependents.
    let classification_changed = next.tags != current.tags
        || next.sources != current.sources
        || next.domain != current.domain
        || next.domain_origin != current.domain_origin
        || next.aliases != current.aliases
        || next.alias_origin != current.alias_origin
        || next.rejected_aliases != current.rejected_aliases
        || next.distinct_from != current.distinct_from;
    let current_changed = content_changed || classification_changed;
    let counterpart_changed = declared_distinct.iter().any(|other_id| {
        graph
            .node(other_id)
            .is_some_and(|other| !other.distinct_from.contains(&id.to_string()))
    });
    if !current_changed && !counterpart_changed {
        let aliases_suggested =
            aliases::suggested(&current.title, &current.aliases, &ctx.schema.synonyms);
        return Ok(UpdateOutcome {
            node: current,
            changed: false,
            propagated: vec![],
            warnings: vec![],
            aliases_suggested,
        });
    }
    let mut propagated = Vec::new();
    if content_changed {
        let note = patch.note.as_deref().unwrap_or("content updated");
        lifecycle::revalidate(
            &mut next.cycle,
            ReviewResult::Changed,
            ctx.schema,
            ctx.now,
            &ctx.actor,
            Some(note),
        );
    }
    if current_changed {
        touch(&mut next.provenance, ctx);
        *graph.node_mut(id).expect("exists") = next;
    }
    for other_id in &declared_distinct {
        let other = graph.node_mut(other_id).expect("validated above");
        if !other.distinct_from.contains(&id.to_string()) {
            other.distinct_from.push(id.to_string());
            lifecycle::record_history(
                &mut other.cycle,
                ctx.schema,
                ctx.now,
                HistoryKind::Distinct,
                &ctx.actor,
                Some(&format!("distinct from {id}: {note}")),
            );
            touch(&mut other.provenance, ctx);
        }
    }
    if content_changed {
        propagated = lifecycle::propagate_suspicion(
            graph,
            id,
            ctx.schema,
            ctx.now,
            &ctx.actor,
            SuspicionCause::ContentUpdated,
            true,
        );
    }
    let node = graph.node(id).expect("exists").clone();
    let aliases_suggested = aliases::suggested(&node.title, &node.aliases, &ctx.schema.synonyms);
    let warnings = sources::source_warnings(&node.sources, Some(ctx.root));
    Ok(UpdateOutcome {
        node,
        changed: true,
        propagated,
        warnings,
        aliases_suggested,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkOutcome {
    pub edge: Edge,
    pub changed: bool,
    pub created: bool,
    pub type_suggestions: Vec<crate::relations::Suggestion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domains_inferred: Vec<DomainInference>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainInference {
    pub node: String,
    pub domain: String,
    pub confidence: f64,
    pub reason: String,
}

/// Creates or updates an edge.
pub fn link(graph: &mut Graph, input: NewEdge, ctx: &Ctx) -> Result<LinkOutcome> {
    if !ctx.schema.relation_types.contains(&input.kind) {
        return Err(
            KgError::invalid(format!("unknown relation type: {:?}", input.kind))
                .at("type")
                .hint(format!("valid: {}", ctx.schema.relation_types.join(", "))),
        );
    }
    for (role, id) in [("from", &input.from), ("to", &input.to)] {
        if graph.node(id).is_none() {
            return Err(KgError::not_found(format!("{role} does not exist: {id:?}")).at(role));
        }
    }
    if input.from == input.to {
        return Err(KgError::invalid("an edge cannot link a node to itself").at("to"));
    }
    let description = input.description.trim().to_string();
    if description.is_empty() {
        return Err(KgError::invalid(
            "every edge needs a 'description' explaining why and how the nodes relate",
        )
        .at("description"));
    }
    let proximity = input.proximity.unwrap_or(ctx.schema.default_proximity);
    if !(0.0..=1.0).contains(&proximity) {
        return Err(KgError::invalid("proximity must be between 0 and 1").at("proximity"));
    }
    secrets::require_confirmation(
        &serde_json::json!({"description": input.description, "sources": input.sources}),
        ctx.secret_confirmed,
        &format!("edge {}->{}", input.from, input.to),
    )?;
    let id = edge_id(&input.from, &input.kind, &input.to);
    if let Some(edge) = graph.edge_mut(&id) {
        let merged = merge_input_sources(ctx, &edge.sources, &input.sources)?;
        if edge.description == description && edge.proximity == proximity && edge.sources == merged
        {
            let edge = edge.clone();
            return Ok(link_outcome(graph, edge, false, false, vec![], ctx));
        }
        let semantic_change = edge.description != description || edge.proximity != proximity;
        edge.description = description;
        edge.proximity = proximity;
        edge.sources = merged;
        if !semantic_change {
            touch(&mut edge.provenance, ctx);
            let edge = edge.clone();
            return Ok(link_outcome(graph, edge, true, false, vec![], ctx));
        }
        let note = input.note.as_deref().unwrap_or("relation updated");
        lifecycle::revalidate(
            &mut edge.cycle,
            ReviewResult::Changed,
            ctx.schema,
            ctx.now,
            &ctx.actor,
            Some(note),
        );
        touch(&mut edge.provenance, ctx);
        let edge = edge.clone();
        return Ok(link_outcome(graph, edge, true, false, vec![], ctx));
    }
    let edge = Edge {
        id,
        from: input.from,
        kind: input.kind,
        to: input.to,
        description,
        proximity,
        sources: merge_input_sources(ctx, &[], &input.sources)?,
        extracted: false,
        cycle: lifecycle::new_cycle(ctx.schema, ctx.now),
        provenance: new_provenance(ctx),
        extra: Default::default(),
    };
    graph.edges.push(edge.clone());
    let mut domains_inferred = Vec::new();
    for endpoint in [&edge.from, &edge.to] {
        let Some(current) = graph.node(endpoint).cloned() else {
            continue;
        };
        if !domains::eligible(&current) {
            continue;
        }
        let inferred = domains::infer(graph, &current, ctx.schema);
        if let Some(domain) = inferred.domain {
            let node = graph
                .node_mut(endpoint)
                .expect("endpoint was validated above");
            node.domain = Some(domain.clone());
            node.domain_origin = Some(crate::model::DomainOrigin::Inferred);
            touch(&mut node.provenance, ctx);
            domains_inferred.push(DomainInference {
                node: endpoint.clone(),
                domain,
                confidence: inferred.confidence,
                reason: inferred.reason.unwrap_or_default(),
            });
        }
    }
    Ok(link_outcome(graph, edge, true, true, domains_inferred, ctx))
}

fn link_outcome(
    graph: &Graph,
    edge: Edge,
    changed: bool,
    created: bool,
    domains_inferred: Vec<DomainInference>,
    ctx: &Ctx<'_>,
) -> LinkOutcome {
    let type_suggestions = crate::relations::suggest(
        graph,
        &edge.from,
        &edge.to,
        &edge.description,
        &ctx.schema.relation_types,
        Some(&edge),
        std::slice::from_ref(&edge.kind),
    );
    let warning = crate::relations::warning(&edge, type_suggestions.first());
    let warnings = if changed {
        sources::source_warnings(&edge.sources, Some(ctx.root))
    } else {
        Vec::new()
    };
    LinkOutcome {
        edge,
        changed,
        created,
        type_suggestions,
        warning,
        warnings,
        domains_inferred,
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevalidateOutcome {
    pub nature: Option<Nature>,
    /// Edges made obsolete because their node was declared invalid.
    pub obsoleted_edges: Vec<String>,
    pub warnings: Vec<String>,
    pub propagated: Vec<String>,
    pub withdrawn: Vec<String>,
}

/// Revalidates a node or edge, refreshes source hashes and propagates the outcome.
pub fn revalidate(
    graph: &mut Graph,
    id: &str,
    result: ReviewResult,
    note: Option<&str>,
    ctx: &Ctx,
) -> Result<RevalidateOutcome> {
    let nature = graph
        .nature_of(id)
        .ok_or_else(|| KgError::not_found(format!("item not found: {id:?}")).at("id"))?;
    let mut out = RevalidateOutcome {
        nature: Some(nature),
        ..Default::default()
    };
    // Resolve the entire evidence set before changing the cycle or any source.
    let refresh = |list: &[Source]| -> Result<Vec<Source>> {
        list.iter().enumerate().map(|(i, s)| {
            if !s.is_local() {
                return Ok(s.clone());
            }
            let mut located = s.clone();
            if let sources::SourceState::Moved(lines) = sources::verify(ctx.root, s) {
                located.lines = Some(lines);
            }
            sources::normalize(ctx.root, &located, ctx.now).map_err(|_| {
                KgError::new("SOURCE_UNVERIFIABLE", format!("cannot verify {}", s.label()))
                    .at(format!("sources[{i}]"))
                    .hint("restore or replace the evidence before revalidation")
            })
        }).collect()
    };
    match nature {
        Nature::Node => {
            let node = graph.node_mut(id).expect("exists");
            if result != ReviewResult::Invalid {
                node.sources = refresh(&node.sources)?;
            }
            lifecycle::revalidate(
                &mut node.cycle,
                result,
                ctx.schema,
                ctx.now,
                &ctx.actor,
                note,
            );
            touch(&mut node.provenance, ctx);
        }
        Nature::Edge => {
            let edge = graph.edge_mut(id).expect("exists");
            if result != ReviewResult::Invalid {
                edge.sources = refresh(&edge.sources)?;
            }
            lifecycle::revalidate(
                &mut edge.cycle,
                result,
                ctx.schema,
                ctx.now,
                &ctx.actor,
                note,
            );
            touch(&mut edge.provenance, ctx);
        }
    }
    if nature == Nature::Node {
        match result {
            ReviewResult::Changed | ReviewResult::Invalid => {
                let cause = if result == ReviewResult::Changed {
                    SuspicionCause::RevalidatedChanged
                } else {
                    SuspicionCause::RevalidatedInvalid
                };
                // before obsoleting the edges: they still lead to dependents, but are not marked
                out.propagated = lifecycle::propagate_suspicion(
                    graph,
                    id,
                    ctx.schema,
                    ctx.now,
                    &ctx.actor,
                    cause,
                    result != ReviewResult::Invalid,
                );
            }
            ReviewResult::Unchanged => out.withdrawn = lifecycle::withdraw_suspicion(graph, id),
        }
        if result == ReviewResult::Invalid {
            let note = format!("propagated from {id}");
            for e in graph.edges.iter_mut() {
                if (e.from == id || e.to == id) && e.cycle.status != Status::Obsolete {
                    lifecycle::revalidate(
                        &mut e.cycle,
                        ReviewResult::Invalid,
                        ctx.schema,
                        ctx.now,
                        &ctx.actor,
                        Some(&note),
                    );
                    touch(&mut e.provenance, ctx);
                    out.obsoleted_edges.push(e.id.clone());
                }
            }
        }
    }
    let item_sources = match nature {
        Nature::Node => &graph.node(id).expect("exists").sources,
        Nature::Edge => &graph.edge(id).expect("exists").sources,
    };
    out.warnings
        .extend(sources::source_warnings(item_sources, Some(ctx.root)));
    Ok(out)
}

/// Opens a task (idempotent). The record's id is the one the task's tag names, so "IE-582",
/// "task-ie-582" and "tarefa-ie-582" are the same task.
pub fn open_task(graph: &mut Graph, task: &str, ctx: &Ctx) -> Result<Task> {
    let (id, _) = tasks::task_id(task)?;
    Ok(tasks::open(graph, &id, ctx))
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphValidation {
    pub errors: Vec<KgError>,
    pub warnings: Vec<String>,
}

/// Checks graph integrity and non-blocking maintenance warnings without reading or writing storage.
pub fn validate_graph_report(graph: &Graph, schema: &Schema) -> GraphValidation {
    use std::collections::HashSet;

    let mut report = GraphValidation {
        errors: schema.errors(),
        warnings: Vec::new(),
    };
    let node_ids: HashSet<&str> = graph.nodes.iter().map(|node| node.id.as_str()).collect();
    let item_ids: HashSet<&str> = graph
        .nodes
        .iter()
        .map(|node| node.id.as_str())
        .chain(graph.edges.iter().map(|edge| edge.id.as_str()))
        .collect();
    let mut seen_nodes = HashSet::new();

    for (i, node) in graph.nodes.iter().enumerate() {
        let path = format!("nodes[{i}]");
        if !seen_nodes.insert(node.id.as_str()) {
            report
                .errors
                .push(KgError::invalid(format!("duplicated node id {:?}", node.id)).at(&path));
        }
        if let Err(error) = validate_node_fields(node, schema) {
            report.errors.push(error.within(&path));
        }
        validate_cycle(&node.cycle, schema, &item_ids, &path, &mut report.errors);
        validate_sources(&node.sources, &path, &mut report.errors);
        validate_provenance(&node.provenance, &path, &mut report.errors);
        for target in &node.distinct_from {
            if !item_ids.contains(target.as_str()) {
                report.warnings.push(format!(
                    "node {}: distinctFrom references a missing node ({target})",
                    node.id
                ));
            }
        }
        for (field, kind) in
            secrets::scan(&serde_json::to_value(node).expect("node serialization is infallible"))
        {
            report.warnings.push(format!(
                "node {}: possible secret in field '{field}' ({kind}); confirm the client authorized storing it",
                node.id
            ));
        }
    }

    let mut seen_edges = HashSet::new();
    for (i, edge) in graph.edges.iter().enumerate() {
        let path = format!("edges[{i}]");
        if !seen_edges.insert(edge.id.as_str()) {
            report
                .errors
                .push(KgError::invalid(format!("duplicated edge id {:?}", edge.id)).at(&path));
        }
        if edge.id != edge_id(&edge.from, &edge.kind, &edge.to) {
            report.errors.push(
                KgError::invalid(format!("edge id {:?} does not match from|type|to", edge.id))
                    .at(&path),
            );
        }
        if !schema.relation_types.contains(&edge.kind) {
            report.errors.push(
                KgError::invalid(format!("unknown relation type {:?}", edge.kind))
                    .at(format!("{path}.type")),
            );
        }
        for (field, end) in [("from", &edge.from), ("to", &edge.to)] {
            if !node_ids.contains(end.as_str()) {
                report.errors.push(
                    KgError::invalid(format!("edge points to a missing node {end:?}"))
                        .at(format!("{path}.{field}")),
                );
            }
        }
        if edge.description.trim().is_empty() {
            report.errors.push(
                KgError::invalid("edge description must not be empty")
                    .at(format!("{path}.description")),
            );
        }
        if !(0.0..=1.0).contains(&edge.proximity) {
            report.errors.push(
                KgError::invalid("edge proximity must be between 0 and 1")
                    .at(format!("{path}.proximity")),
            );
        }
        validate_cycle(&edge.cycle, schema, &item_ids, &path, &mut report.errors);
        validate_sources(&edge.sources, &path, &mut report.errors);
        validate_provenance(&edge.provenance, &path, &mut report.errors);
        for (field, kind) in
            secrets::scan(&serde_json::to_value(edge).expect("edge serialization is infallible"))
        {
            report.warnings.push(format!(
                "edge {}: possible secret in field '{field}' ({kind}); confirm the client authorized storing it",
                edge.id
            ));
        }
    }

    if !schema.domains.is_empty() {
        for node in graph.nodes.iter().filter(|node| {
            node.kind == "service"
                && node.domain.is_none()
                && node.domain_origin != Some(crate::model::DomainOrigin::None)
        }) {
            report
                .warnings
                .push(format!("service without a domain: {}", node.id));
        }
    }
    for (repo, count) in crate::domains::unmapped_repositories(graph, schema) {
        report.warnings.push(format!(
            "repository without a domain mapping: {repo} ({count} nodes)"
        ));
    }
    for (id, degree) in graph.degrees() {
        if degree == 0 {
            report
                .warnings
                .push(format!("isolated node (no edges): {id}"));
        }
    }
    let (task_errors, task_warnings) = crate::tasks::validate_registry(graph);
    report.errors.extend(task_errors);
    report.warnings.extend(task_warnings);
    report
        .errors
        .extend(measurements::graph_errors(graph, schema));
    report
}

/// Error-only compatibility helper for callers that reject invalid graphs.
pub fn validate_graph(graph: &Graph, schema: &Schema) -> Vec<KgError> {
    validate_graph_report(graph, schema).errors
}

fn validate_sources(sources: &[Source], path: &str, errors: &mut Vec<KgError>) {
    for (i, source) in sources.iter().enumerate() {
        let at = format!("{path}.sources[{i}]");
        if source.is_local() && source.hash.is_none() {
            errors.push(KgError::invalid("local source is missing its hash").at(&at));
        }
    }
}

fn validate_provenance(provenance: &Provenance, path: &str, errors: &mut Vec<KgError>) {
    if provenance.created_by.trim().is_empty() {
        errors.push(KgError::invalid("provenance is missing createdBy").at(path));
    }
    for (field, value) in [
        ("session", provenance.session.as_deref()),
        ("updatedBy", provenance.updated_by.as_deref()),
        ("updateSession", provenance.update_session.as_deref()),
    ] {
        if value.is_some_and(|value| value.trim().is_empty()) {
            errors.push(
                KgError::invalid(format!("provenance.{field} must be non-empty text")).at(path),
            );
        }
    }
}

fn validate_cycle(
    cycle: &Cycle,
    schema: &Schema,
    item_ids: &std::collections::HashSet<&str>,
    path: &str,
    errors: &mut Vec<KgError>,
) {
    if cycle.level > schema.max_level() {
        errors.push(
            KgError::invalid(format!(
                "cycle level {} is outside 0..={}",
                cycle.level,
                schema.max_level()
            ))
            .at(format!("{path}.cycle.level")),
        );
    }
    if cycle.history.len() > schema.lifecycle.max_history {
        errors.push(
            KgError::invalid("cycle history exceeds the schema maximum")
                .at(format!("{path}.cycle.history")),
        );
    }
    if cycle.validated_at < cycle.created_at {
        errors.push(
            KgError::invalid("validatedAt is before createdAt")
                .at(format!("{path}.cycle.validatedAt")),
        );
    }
    let mut origins = std::collections::HashSet::new();
    for (i, suspicion) in cycle.suspect_by.iter().enumerate() {
        if !item_ids.contains(suspicion.id.as_str()) {
            errors.push(
                KgError::invalid(format!(
                    "suspicion references a missing item ({})",
                    suspicion.id
                ))
                .at(format!("{path}.cycle.suspectBy[{i}].id")),
            );
        }
        if !origins.insert(suspicion.id.as_str()) {
            errors.push(
                KgError::invalid(format!("duplicate suspicion origin ({})", suspicion.id))
                    .at(format!("{path}.cycle.suspectBy[{i}].id")),
            );
        }
        for (field, value) in [
            ("by", suspicion.by.as_deref()),
            ("session", suspicion.session.as_deref()),
        ] {
            if value.is_some_and(|value| value.trim().is_empty()) {
                errors.push(
                    KgError::invalid(format!("suspicion {field} must be non-empty text"))
                        .at(format!("{path}.cycle.suspectBy[{i}].{field}")),
                );
            }
        }
    }
}
