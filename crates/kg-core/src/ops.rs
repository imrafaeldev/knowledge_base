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
        next.sources = sources::merge(
            &current.sources,
            &normalize_sources(ctx, &patch.sources, "sources")?,
        );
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
        || next.details != current.details
        || next.tags != current.tags
        || next.sources != current.sources;
    let classification_changed = next.domain != current.domain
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
    let new_sources = normalize_sources(ctx, &input.sources, "sources")?;
    let id = edge_id(&input.from, &input.kind, &input.to);
    if let Some(edge) = graph.edge_mut(&id) {
        let merged = sources::merge(&edge.sources, &new_sources);
        if edge.description == description && edge.proximity == proximity && edge.sources == merged
        {
            let edge = edge.clone();
            return Ok(link_outcome(graph, edge, false, false, vec![], ctx));
        }
        edge.description = description;
        edge.proximity = proximity;
        edge.sources = merged;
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
        sources: sources::merge(&[], &new_sources),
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
    let refresh = |list: &[Source], warnings: &mut Vec<String>| -> Vec<Source> {
        list.iter()
            .map(|s| {
                if !s.is_local() {
                    return s.clone();
                }
                match sources::verify(ctx.root, s) {
                    sources::SourceState::Removed | sources::SourceState::Unavailable => {
                        warnings.push(format!("source unavailable: {} (hash kept)", s.label()));
                        s.clone()
                    }
                    _ => sources::normalize(ctx.root, s, ctx.now).unwrap_or_else(|e| {
                        warnings.push(format!("source not revalidated: {e}"));
                        s.clone()
                    }),
                }
            })
            .collect()
    };
    match nature {
        Nature::Node => {
            let node = graph.node_mut(id).expect("exists");
            if result != ReviewResult::Invalid {
                node.sources = refresh(&node.sources, &mut out.warnings);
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
                edge.sources = refresh(&edge.sources, &mut out.warnings);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx<'a>(schema: &'a Schema, root: &'a Path) -> Ctx<'a> {
        Ctx {
            schema,
            root,
            now: crate::time::parse("2026-01-01T00:00:00Z").unwrap(),
            actor: Actor::new("test", Some("s-1".into())),
            secret_confirmed: false,
        }
    }

    fn node(kind: &str, title: &str) -> NewNode {
        NewNode {
            kind: kind.into(),
            title: title.into(),
            summary: format!("{title} summary"),
            sources: vec![sources::parse_short("conversation:test").unwrap()],
            ..Default::default()
        }
    }

    #[test]
    fn public_model_write_operations_match_python_on_the_same_fixture() {
        use std::process::Command;

        let fixture = serde_json::json!({
            "now": "2026-02-03T00:00:00Z",
            "schema": {
                "tiposNo": ["concept"],
                "tiposRelacao": ["related-to", "depends-on"],
                "ciclo": {
                    "intervalosDias": [7, 14, 30, 60, 120, 240],
                    "revisoesParaPromover": 2,
                    "rebaixamentoPorAlteracao": 2,
                    "historicoMaximo": 10,
                    "propagacao": {"depends-on": "origem"},
                    "profundidadePropagacao": 1
                },
                "proximidadePadrao": 0.65,
                "resumoMaximo": 280,
                "dominios": []
            }
        });
        let script = r#"
import json, sys
from kglib import modelo, ciclo
f = json.loads(sys.argv[1])
import os
os.environ["KG_AGORA"] = f["now"]
schema = f["schema"]
graph = {"versaoEsquema": 1, "nos": [], "arestas": []}
def add(title, summary, tags):
    return modelo.adicionar_no(graph, {
        "tipo": "concept", "titulo": title, "resumo": summary, "tags": tags,
        "fontes": [{"tipo": "conversa", "referencia": "fixture"}], "sem_dominio": True
    }, schema, None, ciclo.parse_data(f["now"]), "tester", "s-1")
a = add("Ação Idempotente", "Initial A", ["Foo", "café"])
b = add("Fila de Liquidação", "Initial B", ["Queue"])
edge, _ = modelo.ligar(graph, a["id"], "related-to", b["id"], "A relates to B",
                       schema, None, proximidade=0.65, agora=ciclo.parse_data(f["now"]),
                       por="tester", sessao="s-1")
b, changed, _ = modelo.atualizar_no(
    graph, b["id"], {"resumo": "Updated B"}, schema, None,
    agora=ciclo.parse_data(f["now"]), por="tester", nota="fixture update", sessao="s-1"
)
edge = modelo.retipar(
    graph, edge["id"], "depends-on", schema, agora=ciclo.parse_data(f["now"]),
    por="tester", nota="fixture retype", sessao="s-1"
)
_, obsolete, warnings, suspicions = modelo.revalidar_item(
    graph, a["id"], "alterado", schema, None, agora=ciclo.parse_data(f["now"]),
    por="tester", nota="fixture revalidate", sessao="s-1"
)
def snap(item, edge=False):
    c = item["ciclo"]
    provenance = item.get("procedencia" if edge else "origem", {})
    return {
        "id": item["id"],
        "kind": item["tipo"] if edge else item["tipo"],
        "title": item.get("descricao") if edge else item["titulo"],
        "summary": None if edge else item["resumo"],
        "tags": [] if edge else item.get("tags", []),
        "sources": [s.get("referencia") for s in item.get("fontes", [])],
        "domainOrigin": {"nenhum": "none"}.get(item.get("dominioOrigem"), item.get("dominioOrigem")),
        "status": {"ativo": "active", "suspeito": "suspect", "obsoleto": "obsolete"}.get(c["status"], c["status"]),
        "created": c["criadoEm"],
        "validated": c["validadoEm"],
        "nextReview": c["proximaRevisao"],
        "level": c["nivel"],
        "stable": c["sequenciaEstavel"],
        "reviews": c["revisoes"],
        "history": [{
            "at": h["em"],
            "result": {"criado": "created", "alterado": "changed", "inalterado": "unchanged",
                       "invalido": "invalid", "distinto": "distinct"}.get(h["resultado"], h["resultado"]),
            "by": h.get("por"), "session": h.get("sessao"),
            "note": h.get("nota").replace("tipo: ", "type: ", 1)
                    if h.get("nota", "").startswith("tipo: ") else h.get("nota")
        } for h in c.get("historico", [])],
        "createdBy": provenance.get("criadoPor"),
        "session": provenance.get("sessao"),
        "updatedBy": provenance.get("atualizadoPor"),
        "updatedAt": provenance.get("atualizadoEm"),
        "updateSession": provenance.get("sessaoAtualizacao"),
        "from": item.get("origem") if edge else None,
        "to": item.get("destino") if edge else None
    }
print(json.dumps({
    "nodeA": snap(a),
    "nodeB": snap(b),
    "edge": snap(edge, True),
    "updated": changed,
    "revalidation": {
        "obsoletedEdges": obsolete,
        "warnings": warnings,
        "propagated": suspicions["propagadas"],
        "withdrawn": suspicions["retiradas"]
    }
}))
"#;
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(fixture.to_string())
            .env("PYTHONPATH", project_root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Python reference failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

        let schema = Schema {
            node_types: vec!["concept".into()],
            relation_types: vec!["related-to".into(), "depends-on".into()],
            default_proximity: 0.65,
            lifecycle: crate::schema::LifecycleConfig {
                propagation: [("depends-on".into(), crate::schema::Direction::Source)].into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = ctx(&schema, dir.path());
        ctx.now = crate::time::parse(fixture["now"].as_str().unwrap()).unwrap();
        ctx.actor = Actor::new("tester", Some("s-1".into()));
        let mut graph = Graph::default();
        let add = |title: &str, summary: &str, tags: &[&str]| NewNode {
            kind: "concept".into(),
            title: title.into(),
            summary: summary.into(),
            tags: tags.iter().map(|tag| (*tag).into()).collect(),
            sources: vec![sources::parse_short("conversation:fixture").unwrap()],
            no_domain: true,
            ..Default::default()
        };
        let a = add_node_with_report(
            &mut graph,
            add("Ação Idempotente", "Initial A", &["Foo", "café"]),
            &ctx,
        )
        .unwrap()
        .node;
        let b = add_node_with_report(
            &mut graph,
            add("Fila de Liquidação", "Initial B", &["Queue"]),
            &ctx,
        )
        .unwrap()
        .node;
        let edge = link(
            &mut graph,
            NewEdge {
                from: a.id.clone(),
                kind: "related-to".into(),
                to: b.id.clone(),
                description: "A relates to B".into(),
                proximity: Some(0.65),
                ..Default::default()
            },
            &ctx,
        )
        .unwrap()
        .edge;
        let update = update_node(
            &mut graph,
            &b.id,
            NodePatch {
                summary: Some("Updated B".into()),
                note: Some("fixture update".into()),
                ..Default::default()
            },
            &ctx,
        )
        .unwrap();
        let retyped = crate::merge::retype(
            &mut graph,
            &edge.id,
            "depends-on",
            Some("fixture retype"),
            &ctx,
        )
        .unwrap();
        let revalidated = revalidate(
            &mut graph,
            &a.id,
            ReviewResult::Changed,
            Some("fixture revalidate"),
            &ctx,
        )
        .unwrap();
        let a = graph.node(&a.id).unwrap();
        let b = graph.node(&b.id).unwrap();
        let retyped = graph.edge(&retyped.id).unwrap();
        let snap_node = |node: &Node| {
            serde_json::json!({
                "id": node.id,
                "kind": node.kind,
                "title": node.title,
                "summary": node.summary,
                "tags": node.tags,
                "sources": node.sources.iter().map(|s| &s.reference).collect::<Vec<_>>(),
                "domainOrigin": node.domain_origin.map(|origin| match origin {
                    DomainOrigin::Declared => "declared",
                    DomainOrigin::Inferred => "inferred",
                    DomainOrigin::None => "none",
                }),
                "status": node.cycle.status.as_str(),
                "created": crate::time::format(node.cycle.created_at),
                "validated": crate::time::format(node.cycle.validated_at),
                "nextReview": crate::time::format(node.cycle.next_review_at),
                "level": node.cycle.level,
                "stable": node.cycle.stable_streak,
                "reviews": node.cycle.reviews,
                "history": node.cycle.history.iter().map(|h| serde_json::json!({
                    "at": crate::time::format(h.at),
                    "result": serde_json::to_value(h.result).unwrap(),
                    "by": h.by,
                    "session": h.session,
                    "note": h.note
                })).collect::<Vec<_>>(),
                "createdBy": node.provenance.created_by,
                "session": node.provenance.session,
                "updatedBy": node.provenance.updated_by,
                "updatedAt": node.provenance.updated_at.map(crate::time::format),
                "updateSession": node.provenance.update_session,
                "from": null,
                "to": null
            })
        };
        let snap_edge = serde_json::json!({
            "id": retyped.id,
            "kind": retyped.kind,
            "title": retyped.description,
            "summary": null,
            "tags": [],
            "sources": retyped.sources.iter().map(|s| &s.reference).collect::<Vec<_>>(),
            "domainOrigin": null,
            "status": retyped.cycle.status.as_str(),
            "created": crate::time::format(retyped.cycle.created_at),
            "validated": crate::time::format(retyped.cycle.validated_at),
            "nextReview": crate::time::format(retyped.cycle.next_review_at),
            "level": retyped.cycle.level,
            "stable": retyped.cycle.stable_streak,
            "reviews": retyped.cycle.reviews,
            "history": retyped.cycle.history.iter().map(|h| serde_json::json!({
                "at": crate::time::format(h.at),
                "result": serde_json::to_value(h.result).unwrap(),
                "by": h.by,
                "session": h.session,
                "note": h.note
            })).collect::<Vec<_>>(),
            "createdBy": retyped.provenance.created_by,
            "session": retyped.provenance.session,
            "updatedBy": retyped.provenance.updated_by,
            "updatedAt": retyped.provenance.updated_at.map(crate::time::format),
            "updateSession": retyped.provenance.update_session,
            "from": retyped.from,
            "to": retyped.to
        });
        let actual = serde_json::json!({
            "nodeA": snap_node(a),
            "nodeB": snap_node(b),
            "edge": snap_edge,
            "updated": update.changed,
            "revalidation": {
                "obsoletedEdges": revalidated.obsoleted_edges,
                "warnings": revalidated.warnings,
                "propagated": revalidated.propagated,
                "withdrawn": revalidated.withdrawn
            }
        });
        assert_eq!(actual, expected);
    }

    #[test]
    fn add_link_update_and_propagate() {
        let schema = Schema::default();
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(&schema, dir.path());
        let mut g = Graph::default();
        let a = add_node(&mut g, node("module", "Módulo A"), &c).unwrap();
        assert_eq!(a.id, "module:modulo-a");
        let b = add_node(&mut g, node("concept", "B"), &c).unwrap();
        assert!(add_node(&mut g, node("module", "Módulo A"), &c).is_err());
        let l = link(
            &mut g,
            NewEdge {
                from: a.id.clone(),
                kind: "depends-on".into(),
                to: b.id.clone(),
                description: "A uses B".into(),
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        assert!(l.created);
        let up = update_node(
            &mut g,
            &b.id,
            NodePatch {
                summary: Some("new".into()),
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        assert!(up.changed);
        // A depends on B: both the edge and A become suspect
        assert_eq!(up.propagated, vec![l.edge.id.clone(), a.id.clone()]);
        assert_eq!(g.node(&a.id).unwrap().cycle.status, Status::Suspect);
        // B confirmed unchanged does not withdraw a content-updated suspicion
        let r = revalidate(&mut g, &b.id, ReviewResult::Unchanged, None, &c).unwrap();
        assert!(r.withdrawn.is_empty());
        let r = revalidate(&mut g, &a.id, ReviewResult::Unchanged, None, &c).unwrap();
        assert_eq!(r.nature, Some(Nature::Node));
        assert_eq!(g.node(&a.id).unwrap().cycle.status, Status::Active);
        let r = revalidate(&mut g, &b.id, ReviewResult::Invalid, None, &c).unwrap();
        assert_eq!(r.obsoleted_edges, vec![l.edge.id.clone()]);
        assert!(validate_graph(&g, &schema).is_empty());
    }

    #[test]
    fn withdraws_source_change_suspicion() {
        let schema = Schema::default();
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(&schema, dir.path());
        let mut g = Graph::default();
        let a = add_node(&mut g, node("module", "A"), &c).unwrap();
        let mut other = node("module", "B");
        other.distinct_from.push(a.id.clone());
        other.note = Some("different test fixture".into());
        let b = add_node(&mut g, other, &c).unwrap();
        link(
            &mut g,
            NewEdge {
                from: a.id.clone(),
                kind: "calls".into(),
                to: b.id.clone(),
                description: "x".into(),
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        lifecycle::propagate_suspicion(
            &mut g,
            &b.id,
            &schema,
            c.now,
            &c.actor,
            SuspicionCause::SourceChanged,
            true,
        );
        assert_eq!(g.node(&a.id).unwrap().cycle.status, Status::Suspect);
        let r = revalidate(&mut g, &b.id, ReviewResult::Unchanged, None, &c).unwrap();
        assert_eq!(r.withdrawn.len(), 2);
        assert_eq!(g.node(&a.id).unwrap().cycle.status, Status::Active);
        assert!(g.node(&a.id).unwrap().cycle.divergences.is_empty());
    }

    #[test]
    fn rejects_bad_input() {
        let schema = Schema::default();
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(&schema, dir.path());
        let mut g = Graph::default();
        let mut n = node("nope", "X");
        assert_eq!(
            add_node(&mut g, n.clone(), &c).unwrap_err().path.as_deref(),
            Some("type")
        );
        n.kind = "module".into();
        n.summary = "x".repeat(281);
        assert_eq!(
            add_node(&mut g, n.clone(), &c).unwrap_err().path.as_deref(),
            Some("summary")
        );
        n.summary = "ok".into();
        n.sources.clear();
        assert_eq!(
            add_node(&mut g, n, &c).unwrap_err().path.as_deref(),
            Some("sources")
        );
    }

    #[test]
    fn graph_writes_require_secret_confirmation_without_echoing_values() {
        let schema = Schema::default();
        let dir = tempfile::tempdir().unwrap();
        let mut c = ctx(&schema, dir.path());
        let mut graph = Graph::default();
        let mut sensitive = node("concept", "Credential handling");
        sensitive.details = Some("password = secret-value-92831".into());
        let err = add_node(&mut graph, sensitive, &c).unwrap_err();
        assert_eq!(err.code, "SEGREDO_DETECTADO");
        assert!(!err.message.contains("secret-value-92831"));
        assert!(graph.nodes.is_empty());

        c.secret_confirmed = true;
        let a = add_node(&mut graph, node("concept", "Credential handling"), &c).unwrap();
        let b = add_node(&mut graph, node("service", "Identity provider"), &c).unwrap();
        c.secret_confirmed = false;
        let err = update_node(
            &mut graph,
            &a.id,
            NodePatch {
                details: Some("api_key = confidential-key-938271".into()),
                ..Default::default()
            },
            &c,
        )
        .unwrap_err();
        assert_eq!(err.code, "SEGREDO_DETECTADO");
        assert!(!err.message.contains("confidential-key-938271"));
        assert!(graph.node(&a.id).unwrap().details.is_none());
        let err = update_node(
            &mut graph,
            &a.id,
            NodePatch {
                summary: Some("must not be written".into()),
                note: Some("token = sensitive-history-token-938271".into()),
                ..Default::default()
            },
            &c,
        )
        .unwrap_err();
        assert_eq!(err.code, "SEGREDO_DETECTADO");
        assert!(!err.message.contains("sensitive-history-token-938271"));
        assert_eq!(
            graph.node(&a.id).unwrap().summary,
            "Credential handling summary"
        );

        let err = link(
            &mut graph,
            NewEdge {
                from: a.id.clone(),
                kind: "calls".into(),
                to: b.id.clone(),
                description: "token = sensitive-token-938271".into(),
                ..Default::default()
            },
            &c,
        )
        .unwrap_err();
        assert_eq!(err.code, "SEGREDO_DETECTADO");
        assert!(graph.edges.is_empty());
        c.secret_confirmed = true;
        link(
            &mut graph,
            NewEdge {
                from: a.id,
                kind: "calls".into(),
                to: b.id,
                description: "token = sensitive-token-938271".into(),
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        assert_eq!(graph.edges.len(), 1);
    }

    #[test]
    fn probable_duplicates_are_rejected_but_explicit_distinctions_are_recorded_both_ways() {
        let schema = Schema::default();
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(&schema, dir.path());
        let mut graph = Graph::default();
        let existing = add_node(
            &mut graph,
            NewNode {
                kind: "concept".into(),
                title: "Payment limits".into(),
                summary: "withdrawal limits for each account".into(),
                sources: vec![sources::parse_short("conversation:limit-policy").unwrap()],
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        let mut duplicate = NewNode {
            id: Some("concept:payment-limits-copy".into()),
            kind: "concept".into(),
            title: "Payment limits".into(),
            summary: "withdrawal limits for each account".into(),
            sources: vec![sources::parse_short("conversation:second-policy").unwrap()],
            ..Default::default()
        };
        let err = add_node(&mut graph, duplicate.clone(), &c).unwrap_err();
        assert_eq!(err.code, "NO_PROVAVEL_DUPLICADO");
        assert!(err.extra.as_ref().unwrap().contains_key("candidates"));
        assert_eq!(graph.nodes.len(), 1);

        duplicate.distinct_from.push(existing.id.clone());
        duplicate.note = Some("separate policy for a different account class".into());
        let out = add_node_with_report(&mut graph, duplicate, &c).unwrap();
        assert!(out.possible_duplicates.is_empty());
        assert!(out.node.distinct_from.contains(&existing.id));
        assert!(
            graph
                .node(&existing.id)
                .unwrap()
                .distinct_from
                .contains(&out.node.id)
        );
        assert_eq!(
            graph
                .node(&existing.id)
                .unwrap()
                .cycle
                .history
                .last()
                .unwrap()
                .result,
            HistoryKind::Distinct
        );
    }

    #[test]
    fn generated_acronym_aliases_and_domain_inference_are_persisted() {
        let mut schema = Schema::default();
        schema.domains.push(crate::schema::Domain {
            id: "identity".into(),
            name: "Identity".into(),
            description: "identity credentials".into(),
            extra: Default::default(),
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("source.txt"), "identity source").unwrap();
        schema.domains[0]
            .extra
            .insert("repos".into(), serde_json::json!(["workspace"]));
        let c = ctx(&schema, dir.path());
        let mut graph = Graph::default();
        let first = add_node_with_report(
            &mut graph,
            NewNode {
                kind: "concept".into(),
                title: "Know Your Customer (KYC)".into(),
                summary: "identity verification rules".into(),
                sources: vec![Source {
                    kind: SourceKind::Code,
                    repo: Some("workspace".into()),
                    path: Some("source.txt".into()),
                    lines: None,
                    url: None,
                    reference: None,
                    hash: None,
                    commit: None,
                    uncommitted: false,
                    at: None,
                }],
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        assert_eq!(
            first.domain_inferred.as_ref().map(|c| c.domain.as_str()),
            Some("identity")
        );
        assert!(
            serde_json::to_value(&first)
                .unwrap()
                .get("domainInferred")
                .is_some()
        );
        let first = first.node;
        assert!(first.aliases.contains(&"KYC".into()));
        assert!(first.aliases.contains(&"Know Your Customer".into()));
        assert_eq!(first.domain.as_deref(), Some("identity"));
        assert_eq!(first.domain_origin, Some(DomainOrigin::Inferred));

        let updated = update_node(
            &mut graph,
            &first.id,
            NodePatch {
                title: Some("Customer identity verification".into()),
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        assert!(
            updated
                .node
                .aliases
                .contains(&"Know Your Customer (KYC)".into())
        );
        assert_eq!(
            updated.node.alias_origin["Know Your Customer (KYC)"],
            "titulo-anterior"
        );
    }

    #[test]
    fn explicit_and_no_domain_choices_survive_creation_and_linking() {
        let mut schema = Schema::default();
        for id in ["wallet", "platform"] {
            let mut domain = crate::schema::Domain {
                id: id.into(),
                name: id.into(),
                description: String::new(),
                extra: Default::default(),
            };
            if id == "wallet" {
                domain
                    .extra
                    .insert("repos".into(), serde_json::json!(["wallet-repo"]));
            }
            schema.domains.push(domain);
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("wallet-repo")).unwrap();
        std::fs::write(dir.path().join("wallet-repo/source.txt"), "source").unwrap();
        let c = ctx(&schema, dir.path());
        let mut graph = Graph::default();
        let source = || Source {
            kind: SourceKind::Code,
            repo: Some("wallet-repo".into()),
            path: Some("source.txt".into()),
            lines: None,
            url: None,
            reference: None,
            hash: None,
            commit: None,
            uncommitted: false,
            at: None,
        };
        let explicit = add_node(
            &mut graph,
            NewNode {
                kind: "concept".into(),
                title: "Explicit classification".into(),
                summary: "A neutral fact".into(),
                domain: Some("platform".into()),
                sources: vec![source()],
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        let unclassified = add_node(
            &mut graph,
            NewNode {
                kind: "concept".into(),
                title: "No domain choice".into(),
                summary: "Another neutral fact".into(),
                no_domain: true,
                sources: vec![source()],
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        assert_eq!(
            (explicit.domain.as_deref(), explicit.domain_origin),
            (Some("platform"), Some(DomainOrigin::Declared))
        );
        assert_eq!(
            (unclassified.domain, unclassified.domain_origin),
            (None, Some(DomainOrigin::None))
        );

        let wallet_a = add_node(
            &mut graph,
            NewNode {
                kind: "service".into(),
                title: "Wallet A".into(),
                summary: "Wallet service A".into(),
                domain: Some("wallet".into()),
                sources: vec![sources::parse_short("conversation:a").unwrap()],
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        let mut wallet_b_input = NewNode {
            kind: "service".into(),
            title: "Wallet B".into(),
            summary: "Wallet service B".into(),
            domain: Some("wallet".into()),
            sources: vec![sources::parse_short("conversation:b").unwrap()],
            ..Default::default()
        };
        wallet_b_input.distinct_from.push(wallet_a.id.clone());
        wallet_b_input.note = Some("independent service fixture".into());
        let wallet_b = add_node(&mut graph, wallet_b_input, &c).unwrap();
        for target in [&explicit.id, &unclassified.id] {
            for wallet in [&wallet_a.id, &wallet_b.id] {
                link(
                    &mut graph,
                    NewEdge {
                        from: target.clone(),
                        kind: "related-to".into(),
                        to: wallet.clone(),
                        description: "shares a context".into(),
                        ..Default::default()
                    },
                    &c,
                )
                .unwrap();
            }
        }
        assert_eq!(graph.node(&unclassified.id).unwrap().domain, None);
        assert_eq!(
            graph.node(&explicit.id).unwrap().domain.as_deref(),
            Some("platform")
        );

        let candidate = add_node(
            &mut graph,
            NewNode {
                kind: "module".into(),
                title: "Unclassified module".into(),
                summary: "A neutral module".into(),
                sources: vec![sources::parse_short("conversation:module").unwrap()],
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        link(
            &mut graph,
            NewEdge {
                from: candidate.id.clone(),
                kind: "related-to".into(),
                to: wallet_a.id.clone(),
                description: "first wallet context".into(),
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        let outcome = link(
            &mut graph,
            NewEdge {
                from: candidate.id.clone(),
                kind: "related-to".into(),
                to: wallet_b.id.clone(),
                description: "second wallet context".into(),
                ..Default::default()
            },
            &c,
        )
        .unwrap();
        assert_eq!(
            graph.node(&candidate.id).unwrap().domain.as_deref(),
            Some("wallet")
        );
        assert_eq!(outcome.domains_inferred.len(), 1);
        assert_eq!(outcome.domains_inferred[0].node, candidate.id);
        assert_eq!(outcome.domains_inferred[0].domain, "wallet");
        assert_eq!(
            serde_json::to_value(&outcome).unwrap()["domainsInferred"][0]["domain"],
            "wallet"
        );
    }

    #[test]
    fn graph_validation_reports_integrity_errors_and_secret_warnings_without_echoing_values() {
        let schema = Schema::default();
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(&schema, dir.path());
        let mut graph = Graph::default();
        let item = add_node(&mut graph, node("concept", "Validation fixture"), &c).unwrap();
        let item = graph.node_mut(&item.id).unwrap();
        item.cycle.level = schema.max_level() + 1;
        item.distinct_from.push("concept:missing".into());
        let self_id = item.id.clone();
        item.distinct_from.push(self_id);
        item.details = Some("token ghp_abcdefghijklmnopqrstuvwxyz0123".into());
        item.sources
            .push(sources::parse_short("code:repo:source.rs").unwrap());

        let report = validate_graph_report(&graph, &schema);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.path.as_deref() == Some("nodes[0].cycle.level"))
        );
        assert!(report.errors.iter().any(|error| {
            error.path.as_deref() == Some("nodes[0].sources[1]") && error.message.contains("hash")
        }));
        assert!(
            report
                .warnings
                .iter()
                .any(|warning| warning.contains("distinctFrom"))
        );
        assert!(
            !report
                .errors
                .iter()
                .any(|error| error.message.contains("distinctFrom"))
        );
        assert!(
            report
                .warnings
                .iter()
                .any(|warning| warning.contains("possible secret"))
        );
        assert!(
            !report
                .warnings
                .iter()
                .any(|warning| warning.contains("ghp_abcdefghijklmnopqrstuvwxyz0123"))
        );
    }

    #[test]
    fn graph_validation_matches_python_and_exposes_legacy_only_checks() {
        use std::process::Command;

        let fixture = serde_json::json!({
            "now": "2026-02-03T00:00:00Z",
            "schema": {
                "versaoEsquema": 1,
                "tiposNo": ["conceito"],
                "tiposRelacao": ["relacionado-a"],
                "ciclo": {
                    "intervalosDias": [7, 14, 30, 60, 120, 240],
                    "revisoesParaPromover": 2,
                    "rebaixamentoPorAlteracao": 2,
                    "historicoMaximo": 10,
                    "propagacao": {},
                    "profundidadePropagacao": 1
                },
                "proximidadePadrao": 0.65,
                "resumoMaximo": 280,
                "dominios": [],
                "metricas": []
            },
            "nodes": [
                {
                    "id": "conceito:alpha", "tipo": "conceito", "titulo": "Alpha",
                    "resumo": "A valid fact", "fontes": [{"tipo": "conversa", "referencia": "alpha"}],
                    "detalhes": "token ghp_abcdefghijklmnopqrstuvwxyz0123",
                    "distintoDe": ["conceito:ausente"]
                },
                {
                    "id": "conceito:alpha", "tipo": "conceito", "titulo": "Alpha duplicate",
                    "resumo": "Duplicate id", "fontes": [{"tipo": "conversa", "referencia": "duplicate"}]
                },
                {
                    "id": "conceito:bad", "tipo": "conceito", "titulo": "",
                    "resumo": "Invalid fields", "fontes": [{"tipo": "codigo", "repo": "repo", "caminho": "missing.rs"}],
                    "nivel": 99
                },
                {
                    "id": "conceito:merge-ausente", "tipo": "conceito", "titulo": "Missing target",
                    "resumo": "A merge target does not exist",
                    "fontes": [{"tipo": "conversa", "referencia": "merge-missing"}],
                    "fundidoEm": "conceito:ausente"
                },
                {
                    "id": "conceito:merge-ativo", "tipo": "conceito", "titulo": "Active merge",
                    "resumo": "A merged node is not obsolete",
                    "fontes": [{"tipo": "conversa", "referencia": "merge-active"}],
                    "fundidoEm": "conceito:alpha"
                }
            ],
            "edges": [
                {
                    "id": "edge:broken", "origem": "conceito:alpha", "tipo": "nao-existe",
                    "destino": "conceito:ausente", "descricao": "", "proximidade": 1.5,
                    "fontes": [{"tipo": "codigo", "repo": "repo", "caminho": "missing-edge.rs"}]
                },
                {
                    "id": "edge:broken", "origem": "conceito:alpha", "tipo": "nao-existe",
                    "destino": "conceito:ausente", "descricao": "", "proximidade": 1.5,
                    "fontes": [{"tipo": "codigo", "repo": "repo", "caminho": "missing-edge.rs"}]
                }
            ]
        });
        let script = r#"
import json, sys
from collections import Counter
from kglib import ciclo, modelo
f = json.loads(sys.argv[1])
schema = f["schema"]
now = ciclo.parse_data(f["now"])
def cycle(level=None):
    result = ciclo.novo_ciclo(schema, now)
    if level is not None:
        result["nivel"] = level
    return result
graph = {
    "versaoEsquema": 1,
    "nos": [{
        **item,
        "ciclo": cycle(item.get("nivel"))
    } for item in f["nodes"]],
    "arestas": [{
        **item,
        "ciclo": cycle()
    } for item in f["edges"]],
    "tarefas": {}
}
errors, warnings = modelo.validar_grafo(graph, schema)
def error_kind(value):
    if "id de nó duplicado:" in value:
        return "duplicate-node-id"
    if "o nó exige 'titulo'" in value:
        return "node-title"
    if "nível fora da faixa" in value:
        return "cycle-level"
    if "fonte local sem hash" in value:
        return "source-hash"
    if "fundidoEm' aponta um nó inexistente" in value:
        return "merge-target-missing"
    if "id de aresta duplicado:" in value:
        return "duplicate-edge-id"
    if "id não corresponde a origem|tipo|destino" in value:
        return "edge-id-mismatch"
    if "destino ausente" in value:
        return "edge-to-missing"
    if "tipo de relação desconhecido" in value:
        return "edge-type-unknown"
    if "descrição vazia" in value:
        return "edge-description-empty"
    if "proximidade fora de [0,1]" in value:
        return "edge-proximity-range"
    return "other"
def warning_kind(value):
    if "sem 'origem'" in value or "sem 'procedencia'" in value:
        return "missing-provenance"
    if "distintoDe" in value and "cita um nó inexistente" in value:
        return "missing-distinct-reference"
    if "possível segredo" in value:
        return "possible-secret"
    if "fundido em" in value and "não está obsoleto" in value:
        return "merged-node-not-obsolete"
    if "nó ilhado (sem arestas)" in value:
        return "isolated-node"
    return "other"
print(json.dumps({
    "errors": dict(sorted(Counter(map(error_kind, errors)).items())),
    "warnings": dict(sorted(Counter(map(warning_kind, warnings)).items()))
}))
"#;
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(fixture.to_string())
            .env("PYTHONPATH", project_root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Python reference failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let python: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

        let schema = Schema {
            node_types: vec!["concept".into()],
            relation_types: vec!["related-to".into()],
            lifecycle: crate::schema::LifecycleConfig {
                propagation: Default::default(),
                ..Default::default()
            },
            default_proximity: 0.65,
            ..Default::default()
        };
        let now = crate::time::parse(fixture["now"].as_str().unwrap()).unwrap();
        let legacy_id = |id: &str| id.replace("conceito:", "concept:");
        let sources = |items: &serde_json::Value| {
            items
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    let kind = match item["tipo"].as_str().unwrap() {
                        "codigo" => SourceKind::Code,
                        "conversa" => SourceKind::Conversation,
                        other => panic!("unexpected fixture source type: {other}"),
                    };
                    Source {
                        kind,
                        repo: item
                            .get("repo")
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned),
                        path: item
                            .get("caminho")
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned),
                        lines: None,
                        url: None,
                        reference: item
                            .get("referencia")
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned),
                        hash: None,
                        commit: None,
                        uncommitted: false,
                        at: None,
                    }
                })
                .collect::<Vec<_>>()
        };
        let graph = Graph {
            nodes: fixture["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    let mut cycle = lifecycle::new_cycle(&schema, now);
                    if let Some(level) = item.get("nivel") {
                        cycle.level = level.as_u64().unwrap() as u32;
                    }
                    let mut extra = std::collections::BTreeMap::new();
                    if let Some(target) = item.get("fundidoEm") {
                        extra.insert(
                            "mergedInto".into(),
                            serde_json::json!(legacy_id(target.as_str().unwrap())),
                        );
                    }
                    Node {
                        id: legacy_id(item["id"].as_str().unwrap()),
                        kind: "concept".into(),
                        title: item["titulo"].as_str().unwrap().into(),
                        summary: item["resumo"].as_str().unwrap().into(),
                        details: item
                            .get("detalhes")
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned),
                        tags: Vec::new(),
                        sources: sources(&item["fontes"]),
                        domain: None,
                        domain_origin: None,
                        aliases: Vec::new(),
                        alias_origin: Default::default(),
                        rejected_aliases: Vec::new(),
                        distinct_from: item
                            .get("distintoDe")
                            .and_then(serde_json::Value::as_array)
                            .map(|ids| {
                                ids.iter()
                                    .map(|id| legacy_id(id.as_str().unwrap()))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        cycle,
                        provenance: Default::default(),
                        extra,
                    }
                })
                .collect(),
            edges: fixture["edges"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| Edge {
                    id: item["id"].as_str().unwrap().into(),
                    from: legacy_id(item["origem"].as_str().unwrap()),
                    kind: item["tipo"].as_str().unwrap().into(),
                    to: legacy_id(item["destino"].as_str().unwrap()),
                    description: item["descricao"].as_str().unwrap().into(),
                    proximity: item["proximidade"].as_f64().unwrap(),
                    sources: sources(&item["fontes"]),
                    extracted: false,
                    cycle: lifecycle::new_cycle(&schema, now),
                    provenance: Default::default(),
                    extra: Default::default(),
                })
                .collect(),
            ..Default::default()
        };
        let report = validate_graph_report(&graph, &schema);
        let mut rust_errors = std::collections::BTreeMap::<String, usize>::new();
        for error in report.errors {
            let kind = if error.message.contains("duplicated node id") {
                "duplicate-node-id"
            } else if error.message.contains("a node needs a 'title'") {
                "node-title"
            } else if error.path.as_deref() == Some("nodes[2].cycle.level") {
                "cycle-level"
            } else if error.message.contains("local source is missing its hash") {
                "source-hash"
            } else if error
                .message
                .contains("merge/consolidation target does not exist")
            {
                "merge-target-missing"
            } else if error.message.contains("duplicated edge id") {
                "duplicate-edge-id"
            } else if error.message.contains("does not match from|type|to") {
                "edge-id-mismatch"
            } else if error.message.contains("edge points to a missing node") {
                "edge-to-missing"
            } else if error.message.contains("unknown relation type") {
                "edge-type-unknown"
            } else if error.message.contains("edge description must not be empty") {
                "edge-description-empty"
            } else if error
                .message
                .contains("edge proximity must be between 0 and 1")
            {
                "edge-proximity-range"
            } else {
                "other"
            };
            *rust_errors.entry(kind.into()).or_default() += 1;
        }
        let mut rust_warnings = std::collections::BTreeMap::<String, usize>::new();
        for warning in report.warnings {
            let kind = if warning.contains("distinctFrom references a missing node") {
                "missing-distinct-reference"
            } else if warning.contains("possible secret in field") {
                "possible-secret"
            } else if warning.contains("merged/consolidated into")
                && warning.contains("not obsolete")
            {
                "merged-node-not-obsolete"
            } else if warning.contains("isolated node (no edges)") {
                "isolated-node"
            } else {
                "other"
            };
            *rust_warnings.entry(kind.into()).or_default() += 1;
        }
        let rust = serde_json::json!({"errors": rust_errors, "warnings": rust_warnings});
        for findings in [
            &python["errors"],
            &python["warnings"],
            &rust["errors"],
            &rust["warnings"],
        ] {
            assert!(
                findings.get("other").is_none(),
                "fixture has an uncategorized finding: {findings}"
            );
        }
        let delta = |python: &serde_json::Value, rust: &serde_json::Value| {
            let python = python.as_object().unwrap();
            let rust = rust.as_object().unwrap();
            let keys: std::collections::BTreeSet<_> = python.keys().chain(rust.keys()).collect();
            let mut python_only = std::collections::BTreeMap::new();
            let mut rust_only = std::collections::BTreeMap::new();
            for key in keys {
                let python_count = python
                    .get(key)
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0);
                let rust_count = rust
                    .get(key)
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0);
                if python_count > rust_count {
                    python_only.insert(key, python_count - rust_count);
                } else if rust_count > python_count {
                    rust_only.insert(key, rust_count - python_count);
                }
            }
            serde_json::json!({"pythonOnly": python_only, "rustOnly": rust_only})
        };
        assert_eq!(
            delta(&python["errors"], &rust["errors"]),
            serde_json::json!({
                "pythonOnly": {},
                "rustOnly": {}
            }),
            "Python: {python:#}; Rust: {rust:#}"
        );
        assert_eq!(
            delta(&python["warnings"], &rust["warnings"]),
            serde_json::json!({
                "pythonOnly": {"missing-provenance": 7},
                "rustOnly": {}
            })
        );
    }
}
