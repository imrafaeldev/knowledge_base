//! Node merge and edge retype (legacy `modelo.fundir` / `modelo.retipar`).
//!
//! Every check happens before the graph is touched: on error nothing changed.

use serde::Serialize;
use serde_json::Value;

use crate::lifecycle;
use crate::model::*;
use crate::ops::{Ctx, MAX_ALIASES, clean_aliases, new_provenance, touch, validate_node_fields};
use crate::sources;
use crate::text;
use crate::{KgError, Result};

/// Relation the merge creates from the kept node to the absorbed one.
pub const MERGE_RELATION: &str = "replaces";
/// Tag of nodes and edges maintained by structural extraction.
pub const EXTRACTED_TAG: &str = "extracted";
/// Extra field of an absorbed node pointing at the node it was merged into.
pub const MERGED_INTO: &str = "mergedInto";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeOutcome {
    pub kept: Node,
    pub absorbed: Node,
    pub moved_edges: Vec<Moved>,
    pub merged_edges: Vec<Moved>,
    pub obsoleted_edges: Vec<String>,
    pub replaces: String,
    pub warnings: Vec<String>,
}

/// Final node of a merge chain (A merged into B, B into C → C); `None` if `id` was not merged.
pub fn merge_target(graph: &Graph, id: &str) -> Option<String> {
    let mut current = id.to_string();
    let mut seen = std::collections::HashSet::from([current.clone()]);
    while let Some(next) = graph
        .node(&current)
        .and_then(|n| n.extra.get(MERGED_INTO))
        .and_then(Value::as_str)
    {
        current = next.to_string();
        if !seen.insert(current.clone()) {
            break;
        }
    }
    (current != id).then_some(current)
}

/// Merges the node `absorb` into `keep`: edges are redirected (merged with equivalent ones),
/// sources, tags and aliases merged (the absorbed title becomes an alias), the absorbed node
/// becomes obsolete with `mergedInto`, and a `replaces` edge keep → absorb records the merge.
/// Counts as a `changed` review of the kept node.
pub fn merge(
    graph: &mut Graph,
    keep: &str,
    absorb: &str,
    note: Option<&str>,
    ctx: &Ctx,
) -> Result<MergeOutcome> {
    if keep == absorb {
        return Err(KgError::new(
            "MERGE_SAME_NODE",
            format!("cannot merge {keep:?} into itself"),
        )
        .at("absorb")
        .hint("give two different nodes"));
    }
    for (role, id) in [("keep", keep), ("absorb", absorb)] {
        let Some(node) = graph.node(id) else {
            return Err(KgError::not_found(format!(
                "node to {role} not found: {id:?}; nothing changed"
            ))
            .at(role)
            .hint("check the id with kg_search"));
        };
        if node.cycle.status == Status::Obsolete {
            let target = merge_target(graph, id);
            let mut e = KgError::new(
                "MERGE_OBSOLETE_NODE",
                format!(
                    "the node to {role} ({id}) is already obsolete{}; nothing changed",
                    target
                        .as_ref()
                        .map(|t| format!(" (merged into {t})"))
                        .unwrap_or_default()
                ),
            )
            .at(role);
            e = match target {
                Some(t) => e.hint(format!("use the active node {t}")),
                None => e.hint("merge only active nodes; reactivate it first with kg_revalidate"),
            };
            return Err(e);
        }
    }
    if graph
        .node(absorb)
        .is_some_and(|n| n.tags.iter().any(|t| t == EXTRACTED_TAG))
    {
        return Err(KgError::new("MERGE_EXTRACTED_NODE", format!("{absorb} is maintained by structural extraction, which would recreate it; nothing changed"))
            .at("absorb")
            .hint(format!("keep the extracted node and absorb the other into it: merge keep={absorb} absorb={keep}")));
    }
    if !ctx
        .schema
        .relation_types
        .iter()
        .any(|t| t == MERGE_RELATION)
    {
        return Err(KgError::invalid(format!(
            "the schema lacks the relation type '{MERGE_RELATION}', required by merge"
        )));
    }

    let note = note.map(str::trim).filter(|n| !n.is_empty());
    let text = format!("merge of {absorb} into {keep}");
    let kept_before = graph.node(keep).expect("checked").clone();
    let absorbed_before = graph.node(absorb).expect("checked").clone();
    let mut warnings = Vec::new();

    // 2 (validated first). classification content of the kept node
    let mut kept = kept_before.clone();
    kept.sources = sources::merge(&kept_before.sources, &absorbed_before.sources);
    kept.tags = text::tags(kept_before.tags.iter().chain(absorbed_before.tags.iter()));
    let mut aliases = kept_before.aliases.clone();
    for a in std::iter::once(&absorbed_before.title).chain(absorbed_before.aliases.iter()) {
        let len = text::squash(a).chars().count();
        if !(2..=80).contains(&len) {
            warnings.push(format!("alias not kept (use 2 to 80 characters): {a:?}"));
        } else {
            aliases.push(a.clone());
        }
    }
    let mut cleaned = clean_aliases(&aliases, &kept.title);
    if cleaned.len() > MAX_ALIASES {
        warnings.push(format!("only the first {MAX_ALIASES} aliases were kept"));
        cleaned.truncate(MAX_ALIASES);
    }
    kept.aliases = cleaned;
    kept.distinct_from.retain(|d| d != absorb);
    validate_node_fields(&kept, ctx.schema)?;

    // 1. edges of the absorbed node move to the kept one
    let merge_edge_id = edge_id(keep, MERGE_RELATION, absorb);
    let mut moved = Vec::new();
    let mut merged = Vec::new();
    let mut obsoleted = Vec::new();
    let touching: Vec<Edge> = graph
        .edges
        .iter()
        .filter(|e| e.from == absorb || e.to == absorb)
        .cloned()
        .collect();
    for a in touching {
        let from = if a.from == absorb {
            keep.to_string()
        } else {
            a.from.clone()
        };
        let to = if a.to == absorb {
            keep.to_string()
        } else {
            a.to.clone()
        };
        if from == to {
            // an edge between the two loses its meaning after the merge
            if a.id != merge_edge_id && a.cycle.status != Status::Obsolete {
                let e = graph.edge_mut(&a.id).expect("exists");
                lifecycle::revalidate(
                    &mut e.cycle,
                    ReviewResult::Invalid,
                    ctx.schema,
                    ctx.now,
                    &ctx.actor,
                    Some(&text),
                );
                touch(&mut e.provenance, ctx);
                obsoleted.push(a.id.clone());
            }
            continue;
        }
        let new_id = edge_id(&from, &a.kind, &to);
        let existing = graph.edge(&new_id).cloned();
        match existing {
            None => {
                let e = graph.edge_mut(&a.id).expect("exists");
                e.id = new_id.clone();
                e.from = from;
                e.to = to;
                lifecycle::record_history(
                    &mut e.cycle,
                    ctx.schema,
                    ctx.now,
                    HistoryKind::Changed,
                    &ctx.actor,
                    Some(&format!("{text}: redirected from {}", a.id)),
                );
                touch(&mut e.provenance, ctx);
                moved.push(Moved {
                    from: a.id.clone(),
                    to: new_id,
                });
            }
            Some(existing) => {
                // equivalent edge already exists: keep one (the extracted, else the active one) with both sources
                let existing_obsolete = existing.cycle.status == Status::Obsolete;
                let (stays, goes) = if existing.extracted
                    || !existing_obsolete
                    || a.cycle.status == Status::Obsolete
                {
                    (existing.clone(), a.clone())
                } else {
                    (a.clone(), existing.clone())
                };
                let mut fused = stays.clone();
                fused.id = new_id.clone();
                fused.from = from;
                fused.to = to;
                fused.sources = sources::merge(&stays.sources, &goes.sources);
                fused.proximity = stays.proximity.max(goes.proximity);
                lifecycle::record_history(
                    &mut fused.cycle,
                    ctx.schema,
                    ctx.now,
                    HistoryKind::Changed,
                    &ctx.actor,
                    Some(&format!("{text}: {} merged into {new_id}", a.id)),
                );
                touch(&mut fused.provenance, ctx);
                let pos = graph
                    .edges
                    .iter()
                    .position(|e| e.id == existing.id)
                    .expect("exists");
                graph.edges[pos] = fused;
                graph
                    .edges
                    .retain(|e| !(e.id == a.id && e.from == a.from && e.to == a.to));
                merged.push(Moved {
                    from: a.id.clone(),
                    to: new_id,
                });
            }
        }
    }

    // 3. history: the kept node counts as changed; the absorbed one becomes obsolete pointing at the target
    let summary = moved
        .iter()
        .chain(merged.iter())
        .map(|m| format!("{} → {}", m.from, m.to))
        .collect::<Vec<_>>()
        .join(", ");
    let summary = if summary.is_empty() {
        "none".to_string()
    } else {
        summary
    };
    let extra = note.map(|n| format!("; {n}")).unwrap_or_default();
    lifecycle::revalidate(
        &mut kept.cycle,
        ReviewResult::Changed,
        ctx.schema,
        ctx.now,
        &ctx.actor,
        Some(&format!("{text}; edges moved: {summary}{extra}")),
    );
    touch(&mut kept.provenance, ctx);
    *graph.node_mut(keep).expect("exists") = kept;

    let absorbed = graph.node_mut(absorb).expect("exists");
    absorbed.distinct_from.retain(|d| d != keep);
    absorbed
        .extra
        .insert(MERGED_INTO.into(), Value::String(keep.to_string()));
    lifecycle::revalidate(
        &mut absorbed.cycle,
        ReviewResult::Invalid,
        ctx.schema,
        ctx.now,
        &ctx.actor,
        Some(&format!("merged into {keep}{extra}")),
    );
    touch(&mut absorbed.provenance, ctx);

    // 4. replaces edge (kept → absorbed)
    let description = format!(
        "{} ({absorb}) recorded the same fact and was merged into {keep}.",
        absorbed_before.title
    );
    if let Some(e) = graph.edge_mut(&merge_edge_id) {
        e.description = description;
        e.proximity = 0.9;
        lifecycle::revalidate(
            &mut e.cycle,
            ReviewResult::Changed,
            ctx.schema,
            ctx.now,
            &ctx.actor,
            Some(&text),
        );
        touch(&mut e.provenance, ctx);
    } else {
        graph.edges.push(Edge {
            id: merge_edge_id.clone(),
            from: keep.to_string(),
            kind: MERGE_RELATION.into(),
            to: absorb.to_string(),
            description,
            proximity: 0.9,
            sources: Vec::new(),
            extracted: false,
            cycle: lifecycle::new_cycle(ctx.schema, ctx.now),
            provenance: new_provenance(ctx),
            extra: Default::default(),
        });
    }
    Ok(MergeOutcome {
        kept: graph.node(keep).expect("exists").clone(),
        absorbed: graph.node(absorb).expect("exists").clone(),
        moved_edges: moved,
        merged_edges: merged,
        obsoleted_edges: obsoleted,
        replaces: merge_edge_id,
        warnings,
    })
}

/// Changes the type of an edge, keeping description, sources, proximity and lifecycle (the id
/// changes: it contains the type). Does not revalidate: only appends a `changed` history entry.
pub fn retype(
    graph: &mut Graph,
    id: &str,
    new_type: &str,
    note: Option<&str>,
    ctx: &Ctx,
) -> Result<Edge> {
    let old = graph
        .edge(id)
        .ok_or_else(|| KgError::not_found(format!("edge not found: {id:?}")).at("id"))?
        .clone();
    if !ctx.schema.relation_types.iter().any(|t| t == new_type) {
        return Err(
            KgError::invalid(format!("unknown relation type: {new_type:?}"))
                .at("type")
                .hint(format!("valid: {}", ctx.schema.relation_types.join(", "))),
        );
    }
    if old.cycle.status == Status::Obsolete {
        return Err(KgError::invalid(format!(
            "the edge {id:?} is obsolete; recreate it with kg_link instead of retyping it"
        ))
        .at("id"));
    }
    if old.kind == new_type {
        return Err(
            KgError::invalid(format!("the edge {id:?} already has type {new_type:?}")).at("type"),
        );
    }
    let new_id = edge_id(&old.from, new_type, &old.to);
    if graph.edge(&new_id).is_some() {
        return Err(KgError::conflict(format!(
            "the edge {new_id:?} already exists; nothing changed"
        ))
        .at("type")
        .hint("remove the duplicate or keep the existing edge"));
    }
    let text = format!("type: {} → {new_type}", old.kind);
    let full = match note.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => format!("{text}; {n}"),
        None => text,
    };
    let e = graph.edge_mut(id).expect("exists");
    e.id = new_id;
    e.kind = new_type.to_string();
    lifecycle::record_history(
        &mut e.cycle,
        ctx.schema,
        ctx.now,
        HistoryKind::Changed,
        &ctx.actor,
        Some(&full),
    );
    touch(&mut e.provenance, ctx);
    Ok(e.clone())
}
